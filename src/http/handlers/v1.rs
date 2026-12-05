use laravel::config::Section;
use laravel::http::client;
use laravel::http::sse::EventStream;
use laravel::prelude::*;
use laravel::stream::TryStreamExt;
use serde_json::{Value, json};

use crate::config::JwtConfig;
use crate::http::guards::{AuthFailure, authenticate_v1};
use crate::http::{respond, validate};
use crate::services::executors::{self, UpstreamError};
use crate::services::providers::PROVIDERS;
use crate::services::router::{self, ChatInput};
use crate::services::translator::{self, Format};

fn v1_fail(e: &AuthFailure) -> Response {
    respond::fail(401, e.message())
}

fn upstream_fail(e: &UpstreamError) -> Response {
    let status = if e.status == 0 { 502 } else { e.status };
    respond::fail(status, format!("Upstream lỗi: {}", e.message))
}

/// GET /v1/models — model list từ registry + custom models + combos.
pub async fn models(jwt_config: Section<JwtConfig>, request: Request) -> respond::ApiResult {
    let identity = match authenticate_v1(&request, &jwt_config).await {
        Ok(id) => id,
        Err(e) => return Ok(v1_fail(&e)),
    };
    let _ = identity;
    let mut data: Vec<Value> = Vec::new();
    for p in PROVIDERS {
        for m in p.models {
            data.push(json!({ "id": format!("{}/{}", p.id, m), "object": "model", "created": 0, "owned_by": p.id }));
        }
    }
    // Combos cũng là model có thể gọi được.
    if let Ok(combos) = crate::models::Combo::query().get().await {
        for c in combos {
            data.push(json!({ "id": c.name, "object": "model", "created": 0, "owned_by": "combo" }));
        }
    }
    // F3: custom models + alias trong kv, trừ model bị disabled.
    if let Ok(rows) = crate::models::Kv::query().get().await {
        let disabled: Vec<&str> = rows
            .iter()
            .filter(|r| r.scope == "disabledModels")
            .map(|r| r.key.as_str())
            .collect();
        for row in &rows {
            match row.scope.as_str() {
                "customModels" => {
                    let id = if let Ok(v) = serde_json::from_str::<Value>(&row.value) {
                        match (
                            v.get("provider").and_then(|x| x.as_str()),
                            v.get("model").and_then(|x| x.as_str()),
                        ) {
                            (Some(p), Some(m)) => format!("{}/{}", p, m),
                            _ => row.key.clone(),
                        }
                    } else {
                        row.key.clone()
                    };
                    if !disabled.contains(&id.as_str()) && !disabled.contains(&row.key.as_str()) {
                        data.push(json!({ "id": id, "object": "model", "created": 0, "owned_by": "custom" }));
                    }
                }
                "modelAliases" if !disabled.contains(&row.key.as_str()) => {
                    data.push(json!({ "id": row.key, "object": "model", "created": 0, "owned_by": "alias" }));
                }
                _ => {}
            }
        }
        data.retain(|m| {
            !m.get("id")
                .and_then(|v| v.as_str())
                .is_some_and(|id| disabled.contains(&id))
        });
    }
    Ok(Json(json!({ "object": "list", "data": data })).into_response())
}

/// POST /v1/chat/completions — OpenAI chat completions, stream + non-stream.
/// Lõi: RTK -> dịch -> executor -> fallback -> ghi usage (xem services::router).
pub async fn chat_completions(jwt_config: Section<JwtConfig>, request: Request) -> respond::ApiResult {
    let identity = match authenticate_v1(&request, &jwt_config).await {
        Ok(id) => id,
        Err(e) => return Ok(v1_fail(&e)),
    };
    let body = validate::body(&request).await;
    let model = validate::as_str(&body, "model").unwrap_or("").to_string();
    if model.is_empty() {
        return Ok(respond::bad_request("Thiếu trường model."));
    }
    let stream = validate::as_bool(&body, "stream").unwrap_or(false);
    let mut input = ChatInput {
        body: body.clone(),
        source_format: Format::OpenAi,
        stream,
        model: model.clone(),
    };
    if !stream {
        return match router::execute_non_stream(&mut input, &identity.label, "/v1/chat/completions").await {
            Ok(done) => Ok(Json(done.body).into_response()),
            Err(e) => Ok(upstream_fail(&e)),
        };
    }
    // Stream: chuẩn bị mọi target, mở stream từng cái một — mở lỗi
    // retryable (429/5xx/mạng) thì thử target tiếp theo (D2), như
    // non-stream đã làm. Chỉ khi stream đã mở thành công (header đã
    // commit) mới không fallback nữa.
    Ok(run_stream(&mut input, identity.label.clone(), "/v1/chat/completions").await)
}

/// Chuẩn bị job stream cho `input` rồi mở từng job một (dùng chung
/// cho `/v1/chat/completions` và `/v1/responses`, khác nhau ở
/// `endpoint` — cũng là cờ chọn shape SSE trả về, xem `open_stream`).
async fn run_stream(input: &mut ChatInput, label: String, endpoint: &'static str) -> Response {
    let jobs = match router::prepare_stream(input).await {
        Ok(jobs) if !jobs.is_empty() => jobs,
        Ok(_) => {
            return respond::fail(
                503,
                "Chưa có kết nối nào cho model này. Kết nối provider trước ở Dashboard → Providers.",
            );
        }
        Err(e) => return respond::fail(500, e.to_string()),
    };
    let mut last_fail: Option<StreamOpenFail> = None;
    for job in jobs {
        match open_stream(job, label.clone(), endpoint).await {
            Ok(response) => return response,
            Err(fail) => {
                if fail.retryable {
                    last_fail = Some(fail);
                    continue;
                }
                return respond::fail(fail.status, fail.message);
            }
        }
    }
    let fail = last_fail.unwrap_or(StreamOpenFail {
        retryable: true,
        status: 502,
        message: "Không mở được stream upstream.".to_string(),
    });
    respond::fail(502, fail.message)
}

/// Lỗi lúc MỞ stream upstream (trước khi header commit) — còn
/// fallback được sang target tiếp theo khi `retryable`.
struct StreamOpenFail {
    retryable: bool,
    status: u16,
    message: String,
}

/// Mở stream upstream cho 1 job và trả `EventStream` đã sẵn sàng.
/// Kiểm tra status TRƯỚC khi đọc body: 429/5xx -> lỗi retryable,
/// 4xx khác -> lỗi thật. Không dùng `ensure_successful()` ở đây vì
/// nó gộp mọi status lỗi thành 1 kiểu lỗi, không phân biệt được
/// retryable để fallback.
async fn open_stream(
    job: router::StreamJob,
    label: String,
    endpoint: &'static str,
) -> Result<Response, StreamOpenFail> {
    let router::StreamJob {
        prepared,
        credentials,
        provider_id,
        model,
        source_format,
        target,
    } = job;
    // N1: `endpoint == "/v1/responses"` thì trả SSE theo shape
    // Responses API (xem `translator::ResponsesStreamState`); còn
    // `/v1/chat/completions` trả SSE theo shape OpenAI chat chunk.
    // `endpoint` cũng là endpoint ghi usage (trước đây hardcode
    // `/v1/chat/completions` cho cả hai đường).
    let responses_mode = endpoint == "/v1/responses";
    let is_kiro = provider_id == "kiro";
    let stream_result: Result<EventStream, StreamOpenFail> = (async {
        if is_kiro {
            // Kiro trả AWS event stream (binary), không phải SSE text:
            // đọc raw chunks rồi parse frame.
            let mut req = client::post(prepared.url.as_str());
            for (k, v) in &prepared.headers {
                req = req.header(k.as_str(), v.as_str());
            }
            // SigV4 được ký trong executors qua body — ở đây ký lại bằng
            // helper public của executors (xem `executors::sign_kiro_request`).
            req = executors::sign_kiro_request(req, &credentials, &prepared.body);
            let streamed = req.json(prepared.body.clone()).stream().await.map_err(|e| StreamOpenFail {
                retryable: true,
                status: 0,
                message: format!("Không mở được stream upstream: {e}"),
            })?;
            check_stream_status(&streamed)?;
            let mut chunks = streamed.chunks();
            let model_c = model.clone();
            let provider_c = provider_id.clone();
            let target_c = target.clone();
            let label_c = label.clone();
            return Ok(EventStream::channel(async move |sender| {
                let mut buf: Vec<u8> = Vec::new();
                let mut prompt_tokens = 0i64;
                let mut completion_tokens = 0i64;
                let mut resp_state = translator::ResponsesStreamState::new(&model_c);
                while let Some(chunk) = chunks.try_next().await? {
                    buf.extend_from_slice(&chunk);
                    let (events, consumed) = executors::parse_event_frames(&buf);
                    buf.drain(..consumed);
                    for (event_type, payload) in events {
                        if let Some((text, finish)) = executors::kiro_event_to_delta(&event_type, &payload) {
                            if let Some(u) = payload.get("usage") {
                                prompt_tokens = u.get("inputTokens").and_then(|v| v.as_i64()).unwrap_or(prompt_tokens);
                                completion_tokens = u.get("outputTokens").and_then(|v| v.as_i64()).unwrap_or(completion_tokens);
                                resp_state.prompt_tokens = prompt_tokens;
                                resp_state.completion_tokens = completion_tokens;
                            }
                            if responses_mode {
                                for ev in resp_state.push_text(&text) {
                                    sender.send(ev).await?;
                                }
                                if finish.is_some() {
                                    for ev in resp_state.finish() {
                                        sender.send(ev).await?;
                                    }
                                }
                            } else {
                                if !text.is_empty() {
                                    let delta = json!({
                                        "id": format!("chatcmpl-{}", uuid::Uuid::new_v4()),
                                        "object": "chat.completion.chunk",
                                        "created": crate::services::jwt::now_epoch(),
                                        "model": model_c,
                                        "choices": [{ "index": 0, "delta": { "role": "assistant", "content": text }, "finish_reason": null }],
                                    });
                                    sender.send(delta.to_string()).await?;
                                }
                                if finish.is_some() {
                                    let delta = json!({
                                        "id": format!("chatcmpl-{}", uuid::Uuid::new_v4()),
                                        "object": "chat.completion.chunk",
                                        "created": crate::services::jwt::now_epoch(),
                                        "model": model_c,
                                        "choices": [{ "index": 0, "delta": {}, "finish_reason": "stop" }],
                                    });
                                    sender.send(delta.to_string()).await?;
                                }
                            }
                        }
                    }
                }
                if responses_mode && !resp_state.completed {
                    for ev in resp_state.finish() {
                        sender.send(ev).await?;
                    }
                }
                sender.send("[DONE]").await?;
                router::record_usage(
                    &provider_c,
                    &model_c,
                    target_c.connection_id.as_deref(),
                    &label_c,
                    endpoint,
                    prompt_tokens,
                    completion_tokens,
                    "success",
                )
                .await;
                Ok(())
            })
            .without_end_event());
        }
        let mut req = client::post(prepared.url.as_str());
        for (k, v) in &prepared.headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let streamed = req.json(prepared.body.clone()).stream().await.map_err(|e| StreamOpenFail {
            retryable: true,
            status: 0,
            message: format!("Không mở được stream upstream: {e}"),
        })?;
        check_stream_status(&streamed)?;
        let mut events = streamed.events();
        let model_c = model.clone();
        let provider_c = provider_id.clone();
        let target_c = target.clone();
        let label_c = label.clone();
        let source_c = source_format;
        Ok(EventStream::channel(async move |sender| {
            let mut prompt_tokens = 0i64;
            let mut completion_tokens = 0i64;
            let mut resp_state = translator::ResponsesStreamState::new(&model_c);
            while let Some(event) = events.try_next().await? {
                let data = event.data();
                if data == "[DONE]" {
                    break;
                }
                // Ghi usage từ chunk có usage. OpenAI native: `usage`
                // ở chunk cuối. F7: Claude gửi usage trong
                // `message_start`/`message_delta` (`input_tokens` /
                // `output_tokens`); Codex gửi trong
                // `response.completed` -> `response.usage`.
                if let Ok(v) = serde_json::from_str::<Value>(data) {
                    if let Some(u) = v.get("usage") {
                        prompt_tokens = u
                            .get("prompt_tokens")
                            .or_else(|| u.get("input_tokens"))
                            .and_then(|x| x.as_i64())
                            .unwrap_or(prompt_tokens);
                        completion_tokens = u
                            .get("completion_tokens")
                            .or_else(|| u.get("output_tokens"))
                            .and_then(|x| x.as_i64())
                            .unwrap_or(completion_tokens);
                    }
                    if let Some(u) = v.get("response").and_then(|r| r.get("usage")) {
                        prompt_tokens = u.get("input_tokens").and_then(|x| x.as_i64()).unwrap_or(prompt_tokens);
                        completion_tokens = u.get("output_tokens").and_then(|x| x.as_i64()).unwrap_or(completion_tokens);
                    }
                }
                if responses_mode {
                    // N1: `/v1/responses` stream trả event Responses.
                    // Codex native đã đúng shape -> passthrough.
                    // Provider khác: chuẩn hóa về OpenAI chunk rồi
                    // dịch sang Responses (delta/completed).
                    if provider_c == "codex" {
                        sender.send(data.to_string()).await?;
                    } else if let Some(openai_chunk) =
                        executors::translate_sse_event(&provider_c, data, &model_c)
                        && let Ok(chunk) = serde_json::from_str::<Value>(&openai_chunk)
                    {
                        for ev in resp_state.push_openai_chunk(&chunk) {
                            sender.send(ev).await?;
                        }
                        prompt_tokens = resp_state.prompt_tokens;
                        completion_tokens = resp_state.completion_tokens;
                    }
                } else {
                    let out = match source_c {
                        Format::OpenAi => {
                            executors::translate_sse_event(&provider_c, data, &model_c)
                        }
                        _ => Some(data.to_string()),
                    };
                    if let Some(out) = out {
                        sender.send(out).await?;
                    }
                }
            }
            // Upstream kết thúc mà không có chunk finish (vd mock
            // generic chỉ gửi text rồi `[DONE]`): đóng Responses
            // bằng `response.completed` trước `[DONE]`.
            if responses_mode && provider_c != "codex" && !resp_state.completed {
                for ev in resp_state.finish() {
                    sender.send(ev).await?;
                }
            }
            sender.send("[DONE]").await?;
            router::record_usage(
                &provider_c,
                &model_c,
                target_c.connection_id.as_deref(),
                &label_c,
                endpoint,
                prompt_tokens,
                completion_tokens,
                "success",
            )
            .await;
            Ok(())
        })
        .without_end_event())
    })
    .await;
    match stream_result {
        Ok(stream) => Ok(stream.into_response()),
        Err(fail) => Err(fail),
    }
}

/// Kiểm tra status của response stream TRƯỚC khi đọc body (header
/// chưa commit nên còn fallback được): 429/5xx -> lỗi retryable,
/// 4xx khác -> lỗi thật, dừng ngay không thử target khác.
fn check_stream_status(streamed: &client::StreamedResponse) -> Result<(), StreamOpenFail> {
    let status = streamed.status().as_u16();
    if (200..300).contains(&status) {
        return Ok(());
    }
    Err(StreamOpenFail {
        retryable: status == 429 || status >= 500,
        status,
        message: format!("Upstream lỗi: {status}"),
    })
}

/// POST /v1/messages — Anthropic Messages API.
pub async fn messages(jwt_config: Section<JwtConfig>, request: Request) -> respond::ApiResult {
    let identity = match authenticate_v1(&request, &jwt_config).await {
        Ok(id) => id,
        Err(e) => return Ok(v1_fail(&e)),
    };
    let body = validate::body(&request).await;
    let model = validate::as_str(&body, "model").unwrap_or("").to_string();
    if model.is_empty() {
        return Ok(respond::bad_request("Thiếu trường model."));
    }
    let stream = validate::as_bool(&body, "stream").unwrap_or(false);
    let mut input = ChatInput {
        body: body.clone(),
        source_format: Format::Claude,
        stream,
        model: model.clone(),
    };
    if stream {
        // MVP: messages stream đi qua chat_completions stream rồi dịch
        // ngược từng chunk — hiện trả 501, làm ở vòng sau.
        return Ok(respond::fail(
            501,
            "POST /v1/messages stream chưa hỗ trợ trong MVP — dùng stream=false hoặc /v1/chat/completions.",
        ));
    }
    match router::execute_non_stream(&mut input, &identity.label, "/v1/messages").await {
        // `translate_from_native` đã dịch response về format Claude
        // (xem services::router) nên trả thẳng `done.body`.
        Ok(done) => Ok(Json(done.body).into_response()),
        Err(e) => Ok(upstream_fail(&e)),
    }
}

/// POST /v1/responses — OpenAI Responses API (Codex dùng).
pub async fn responses(jwt_config: Section<JwtConfig>, request: Request) -> respond::ApiResult {
    let identity = match authenticate_v1(&request, &jwt_config).await {
        Ok(id) => id,
        Err(e) => return Ok(v1_fail(&e)),
    };
    let body = validate::body(&request).await;
    let model = validate::as_str(&body, "model").unwrap_or("").to_string();
    if model.is_empty() {
        return Ok(respond::bad_request("Thiếu trường model."));
    }
    // Giữ nguyên body Responses làm input (source_format =
    // OpenAiResponses); router dịch sang format native từng provider
    // (F1: Codex nhận đúng shape Responses, provider khác nhận chat
    // đã dịch từ Responses). Response trả về cũng đã ở format
    // Responses nhờ `translate_from_native`.
    // N1: đọc cờ `stream` (trước đây hardcode `stream: false` nên
    // client yêu cầu stream vẫn nhận JSON nguyên khối im lặng).
    let stream = validate::as_bool(&body, "stream").unwrap_or(false);
    let mut input = ChatInput {
        body: body.clone(),
        source_format: Format::OpenAiResponses,
        stream,
        model: model.clone(),
    };
    if !stream {
        return match router::execute_non_stream(&mut input, &identity.label, "/v1/responses").await {
            Ok(done) => Ok(Json(done.body).into_response()),
            Err(e) => Ok(upstream_fail(&e)),
        };
    }
    // Stream Responses: Codex native passthrough event Responses;
    // provider khác chuẩn hóa về OpenAI chunk rồi dịch sang
    // `response.output_text.delta` / `response.completed`.
    Ok(run_stream(&mut input, identity.label.clone(), "/v1/responses").await)
}

/// POST /v1/messages/count_tokens — đếm token (ước lượng khi provider
/// không có endpoint đếm: ~4 ký tự / token).
pub async fn count_tokens(jwt_config: Section<JwtConfig>, request: Request) -> respond::ApiResult {
    let _identity = match authenticate_v1(&request, &jwt_config).await {
        Ok(id) => id,
        Err(e) => return Ok(v1_fail(&e)),
    };
    let body = validate::body(&request).await;
    let text = body.to_string();
    let estimate = (text.chars().count() as i64 + 3) / 4;
    Ok(Json(json!({ "input_tokens": estimate })).into_response())
}

/// Các endpoint media ngoài MVP: khai báo + 501 rõ ràng.
pub async fn not_implemented(jwt_config: Section<JwtConfig>, request: Request) -> respond::ApiResult {
    let _identity = match authenticate_v1(&request, &jwt_config).await {
        Ok(id) => id,
        Err(e) => return Ok(v1_fail(&e)),
    };
    Ok(respond::fail(
        501,
        "Endpoint này chưa hỗ trợ trong MVP (media/embeddings/search).",
    ))
}
