use laravel::model::{create, update};
use laravel::time::Timestamp;
use serde_json::{Value, json};

use super::credentials;
use super::executors::{self, PreparedRequest, UpstreamError};
use super::providers::{PROVIDERS, find_provider, split_model_id};
use super::rtk;
use super::translator::{self, Format};
use crate::models::{Combo, Kv, ProviderConnection, UsageDaily, UsageHistory};

/// Một đích gọi upstream đã resolve: provider + model + connection.
#[derive(Debug, Clone)]
pub struct Target {
    pub provider_id: String,
    pub model: String,
    pub connection_id: Option<String>,
    pub credentials: Value,
}

/// Body chat đã chuẩn hóa cho pipeline.
pub struct ChatInput {
    pub body: Value,
    pub source_format: Format,
    pub stream: bool,
    pub model: String,
}

/// Kết quả pipeline non-stream.
pub struct ChatDone {
    pub body: Value,
    pub usage: Usage,
}

#[derive(Debug, Clone, Default)]
pub struct Usage {
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
}

/// Job stream: handler dùng `prepared` để mở stream upstream trong
/// `EventStream::channel`, dịch từng event rồi ghi usage khi kết thúc.
pub struct StreamJob {
    pub prepared: PreparedRequest,
    pub credentials: Value,
    pub provider_id: String,
    pub model: String,
    pub source_format: Format,
    pub target: Target,
}

/// Resolve `model` thành danh sách target theo thứ tự thử:
/// combo (tên combo trong DB) -> từng model trong combo; hoặc
/// `provider/model`; hoặc model trần (thử theo registry default).
pub async fn resolve_targets(model_id: &str) -> laravel::Result<Vec<Target>> {
    let mut model_ids: Vec<String> = Vec::new();
    if let Some(combo) = Combo::query().filter(Combo::name.eq(model_id)).first().await?
        && let Ok(list) = serde_json::from_str::<Vec<String>>(&combo.models)
    {
        model_ids = list;
    }
    if model_ids.is_empty() {
        model_ids.push(model_id.to_string());
    }
    let mut targets = Vec::new();
    for mid in model_ids {
        // F4: model trần (không prefix) — thử alias, custom model, rồi
        // tên model trong registry trước khi bỏ qua. Model trong
        // `disabledModels` bị bỏ qua (không route tới).
        let mid = resolve_bare_model(&mid).await;
        if is_disabled_model(&mid).await {
            continue;
        }
        let (provider, model) = split_model_id(&mid);
        let Some(provider_id) = provider else {
            continue;
        };
        let Some(def) = find_provider(provider_id) else {
            continue;
        };
        let _ = def;
        let connections = ProviderConnection::query()
            .filter(ProviderConnection::provider.eq(provider_id))
            .filter(ProviderConnection::is_active.eq(true))
            .order_by(ProviderConnection::priority)
            .get()
            .await?;
        if connections.is_empty() {
            // Không có connection: vẫn tạo target rỗng để handler trả
            // lỗi rõ ràng thay vì 500 chung chung.
            targets.push(Target {
                provider_id: provider_id.to_string(),
                model: model.to_string(),
                connection_id: None,
                credentials: json!({}),
            });
            continue;
        }
        for conn in connections {
            let creds = credentials::decrypt_data(&conn.data).unwrap_or(json!({}));
            targets.push(Target {
                provider_id: provider_id.to_string(),
                model: model.to_string(),
                connection_id: Some(conn.id.clone()),
                credentials: creds,
            });
        }
    }
    Ok(targets)
}

/// Resolve model trần (không `provider/`): alias (`modelAliases`)
/// -> custom model (`customModels`, value JSON `{provider, model}`
/// hoặc chuỗi `provider/model`) -> tên model trong registry.
/// Trả lại id đã có prefix, hoặc nguyên id nếu không khớp gì.
async fn resolve_bare_model(mid: &str) -> String {
    if mid.contains('/') {
        return mid.to_string();
    }
    if let Ok(Some(row)) = Kv::query()
        .filter(Kv::scope.eq("modelAliases"))
        .filter(Kv::key.eq(mid))
        .first()
        .await
        && let Ok(v) = serde_json::from_str::<Value>(&row.value)
        && let Some(s) = v.as_str()
    {
        return s.to_string();
    }
    if let Ok(Some(row)) = Kv::query()
        .filter(Kv::scope.eq("customModels"))
        .filter(Kv::key.eq(mid))
        .first()
        .await
    {
        if let Ok(v) = serde_json::from_str::<Value>(&row.value) {
            if let (Some(p), Some(m)) = (
                v.get("provider").and_then(|x| x.as_str()),
                v.get("model").and_then(|x| x.as_str()),
            ) {
                return format!("{}/{}", p, m);
            }
            if let Some(s) = v.as_str() {
                return s.to_string();
            }
        }
        return row.value.clone();
    }
    for p in PROVIDERS {
        if p.models.contains(&mid) || p.default_model == mid {
            return format!("{}/{}", p.id, mid);
        }
    }
    mid.to_string()
}

async fn is_disabled_model(mid: &str) -> bool {
    Kv::query()
        .filter(Kv::scope.eq("disabledModels"))
        .filter(Kv::key.eq(mid))
        .first()
        .await
        .map(|r| r.is_some())
        .unwrap_or(false)
}

/// Dịch body client sang format native của provider đích.
/// LƯU Ý: RTK KHÔNG chạy ở đây — nó chạy MỘT lần trước vòng lặp
/// target ở `execute_non_stream` / `prepare_stream` (F5: chạy lại
/// trên mỗi target sẽ nén kép body đã nén).
pub fn translate_to_native(input: &mut ChatInput, target: &Target) -> Value {
    let def = find_provider(&target.provider_id);
    let native = def.map(|d| d.native_format).unwrap_or("openai");
    match (input.source_format, native) {
        (Format::OpenAi, "claude") => translator::openai_to_claude(&input.body, &target.model),
        (Format::Claude, "openai") => translator::claude_to_openai(&input.body, &target.model),
        (Format::OpenAi, "gemini") => translator::openai_to_gemini(&input.body, &target.model),
        (Format::OpenAi, "kiro") => translator::openai_to_kiro(&input.body, &target.model),
        // F1: chat <-> Responses (Codex).
        (Format::OpenAi, "responses") => translator::openai_to_responses(&input.body, &target.model),
        (Format::OpenAiResponses, "responses") => {
            let mut b = input.body.clone();
            b["model"] = Value::String(target.model.clone());
            b
        }
        (Format::OpenAiResponses, "openai") => {
            let chat = translator::responses_request_to_chat(&input.body);
            let mut b = chat;
            b["model"] = Value::String(target.model.clone());
            b
        }
        (Format::OpenAiResponses, "claude") => {
            let chat = translator::responses_request_to_chat(&input.body);
            translator::openai_to_claude(&chat, &target.model)
        }
        (Format::OpenAiResponses, "gemini") => {
            let chat = translator::responses_request_to_chat(&input.body);
            translator::openai_to_gemini(&chat, &target.model)
        }
        (Format::OpenAiResponses, "kiro") => {
            let chat = translator::responses_request_to_chat(&input.body);
            translator::openai_to_kiro(&chat, &target.model)
        }
        (Format::Claude, "responses") => {
            let chat = translator::claude_to_openai(&input.body, &target.model);
            translator::openai_to_responses(&chat, &target.model)
        }
        (Format::Claude, "claude") => {
            let mut b = input.body.clone();
            b["model"] = Value::String(target.model.clone());
            b
        }
        // Các cặp còn lại: giữ nguyên body, chỉ đổi model (provider
        // OpenAI-compatible nhận trực tiếp).
        _ => {
            let mut b = input.body.clone();
            b["model"] = Value::String(target.model.clone());
            b
        }
    }
}

/// Dịch response upstream (non-stream) về format client.
/// Hai bước: native -> chat completion chuẩn, rồi chat -> format
/// client (OpenAI / Responses / Claude). Nhờ vậy mọi cặp provider
/// x format client đều có đường về, kể cả Codex (F1).
pub fn translate_from_native(provider_id: &str, body: &Value, model: &str, source_format: Format) -> Value {
    // Bước 1: native -> chat completion.
    let chat: Value = match provider_id {
        "claude" => translator::claude_to_openai_response(body, model),
        "antigravity" | "gemini" => translator::gemini_to_openai(body, model),
        "codex" => translator::responses_to_openai(body, model),
        "kiro" => {
            // Kiro non-stream: `execute_kiro` đã buffer event stream
            // thành `{content, usage:{input_tokens, output_tokens}}`.
            let text = body.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let usage = body.get("usage").cloned().unwrap_or(json!({}));
            json!({
                "id": format!("chatcmpl-{}", uuid::Uuid::new_v4()),
                "object": "chat.completion",
                "created": crate::services::jwt::now_epoch(),
                "model": model,
                "choices": [{ "index": 0, "message": { "role": "assistant", "content": text }, "finish_reason": "stop" }],
                "usage": {
                    "prompt_tokens": usage.get("input_tokens").cloned().unwrap_or(json!(0)),
                    "completion_tokens": usage.get("output_tokens").cloned().unwrap_or(json!(0)),
                    "total_tokens": json!(usage.get("input_tokens").and_then(|v| v.as_i64()).unwrap_or(0) + usage.get("output_tokens").and_then(|v| v.as_i64()).unwrap_or(0)),
                },
            })
        }
        _ => body.clone(),
    };
    // Bước 2: chat -> format client.
    match source_format {
        Format::OpenAi => chat,
        Format::OpenAiResponses => translator::openai_response_to_responses(&chat, model),
        Format::Claude => translator::openai_chat_to_claude_response(&chat, model),
        // Client Gemini native: không có endpoint /v1 cho format này
        // trong MVP — trả chat completion (ghi chú trong thay-doi.md).
        _ => chat,
    }
}

/// Đọc usage từ body upstream đã dịch về format client. Body có thể ở
/// dạng OpenAI (`usage.prompt_tokens/completion_tokens`), Claude/Responses
/// (`usage.input_tokens/output_tokens`) hoặc Gemini native
/// (`usageMetadata.promptTokenCount/candidatesTokenCount`).
fn usage_from_body(body: &Value) -> Usage {
    let u = body.get("usage").cloned().unwrap_or(json!({}));
    let meta = body.get("usageMetadata").cloned().unwrap_or(json!({}));
    Usage {
        prompt_tokens: u
            .get("prompt_tokens")
            .or_else(|| u.get("input_tokens"))
            .or_else(|| meta.get("promptTokenCount"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
        completion_tokens: u
            .get("completion_tokens")
            .or_else(|| u.get("output_tokens"))
            .or_else(|| meta.get("candidatesTokenCount"))
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
    }
}

/// Pipeline non-stream: thử từng target cho tới khi thành công.
/// Lỗi retryable (429/5xx/mạng) -> target tiếp theo; lỗi khác -> dừng
/// và trả lỗi đó ngay (không đốt quota account khác vô ích).
pub async fn execute_non_stream(
    input: &mut ChatInput,
    api_key_label: &str,
    endpoint: &str,
) -> Result<ChatDone, UpstreamError> {
    let targets = resolve_targets(&input.model).await.map_err(|e| UpstreamError {
        status: 500,
        message: e.to_string(),
    })?;
    if targets.is_empty() {
        // F4: không resolve được target nào — model sai format hoặc
        // bị disabled, không phải lỗi upstream: trả 400 nói rõ.
        return Err(UpstreamError {
            status: 400,
            message: "Model không hợp lệ: dùng dạng provider/model (vd claude/claude-sonnet-5), tên model trong registry, alias hoặc custom model; model bị tắt trong disabledModels cũng không gọi được.".to_string(),
        });
    }
    // F5: RTK chạy MỘT lần cho cả pipeline, trước vòng lặp target.
    let stats = rtk::compress_messages(&mut input.body);
    if stats.compressed_messages > 0 {
        tracing::info!(
            "RTK: nén {} message, tiết kiệm {} ký tự",
            stats.compressed_messages,
            stats.saved_chars
        );
    }
    let mut last_err: Option<UpstreamError> = None;
    for target in &targets {
        let Some(def) = find_provider(&target.provider_id) else {
            continue;
        };
        let Some(_) = &target.connection_id else {
            last_err = Some(UpstreamError {
                status: 503,
                message: format!("chưa có kết nối nào cho provider {}", target.provider_id),
            });
            continue;
        };
        let native_body = translate_to_native(input, target);
        let prepared = executors::prepare(def, &target.credentials, native_body, &target.model);
        // F2: Kiro trả AWS event-stream (binary), không phải JSON —
        // dùng đường parse frame riêng thay vì `execute_json`.
        let result = if target.provider_id == "kiro" {
            executors::execute_kiro(&prepared, &target.credentials).await
        } else {
            executors::execute_json(&prepared, &target.credentials).await
        };
        match result {
            Ok(raw) => {
                let body = translate_from_native(&target.provider_id, &raw, &target.model, input.source_format);
                let usage = usage_from_body(&body);
                record_usage(
                    &target.provider_id,
                    &target.model,
                    target.connection_id.as_deref(),
                    api_key_label,
                    endpoint,
                    usage.prompt_tokens,
                    usage.completion_tokens,
                    "success",
                )
                .await;
                return Ok(ChatDone { body, usage });
            }
            Err(e) => {
                if e.retryable() {
                    last_err = Some(e);
                    continue;
                }
                return Err(e);
            }
        }
    }
    Err(last_err.unwrap_or(UpstreamError {
        status: 503,
        message: "không có target nào khả dụng".to_string(),
    }))
}

/// Chuẩn bị job stream cho MỌI target còn dùng được, theo thứ tự
/// fallback. Handler mở stream từng job một: mở lỗi retryable (429/5xx/
/// mạng) thì thử job tiếp theo, như non-stream đã làm; chỉ khi header
/// đã commit (stream đã mở thành công) mới không fallback nữa.
pub async fn prepare_stream(input: &mut ChatInput) -> laravel::Result<Vec<StreamJob>> {
    let targets = resolve_targets(&input.model).await?;
    // F5: RTK chạy MỘT lần cho cả pipeline, trước vòng lặp target.
    let stats = rtk::compress_messages(&mut input.body);
    if stats.compressed_messages > 0 {
        tracing::info!(
            "RTK: nén {} message, tiết kiệm {} ký tự",
            stats.compressed_messages,
            stats.saved_chars
        );
    }
    let mut jobs = Vec::new();
    for target in &targets {
        let Some(def) = find_provider(&target.provider_id) else {
            continue;
        };
        let Some(_) = &target.connection_id else {
            continue;
        };
        let native_body = translate_to_native(input, target);
        let mut body = native_body;
        body["stream"] = Value::Bool(true);
        let prepared = executors::prepare(def, &target.credentials, body, &target.model);
        jobs.push(StreamJob {
            prepared,
            credentials: target.credentials.clone(),
            provider_id: target.provider_id.clone(),
            model: target.model.clone(),
            source_format: input.source_format,
            target: target.clone(),
        });
    }
    Ok(jobs)
}

/// Ghi usage sau mỗi request: 1 dòng `usageHistory` + merge `usageDaily`.
/// Không bao giờ làm hỏng response chính khi ghi lỗi — lỗi ghi usage
/// chỉ log, không trả về caller (ghi usage là best-effort).
#[allow(clippy::too_many_arguments)]
pub async fn record_usage(
    provider: &str,
    model: &str,
    connection_id: Option<&str>,
    api_key_label: &str,
    endpoint: &str,
    prompt_tokens: i64,
    completion_tokens: i64,
    status: &str,
) {
    let now: Timestamp = laravel::now().into();
    let result: laravel::Result<()> = async {
        let _row: UsageHistory = create!(UsageHistory {
            timestamp: now,
            provider: Some(provider.to_string()),
            model: Some(model.to_string()),
            connection_id: connection_id.map(str::to_string),
            api_key: Some(api_key_label.to_string()),
            endpoint: Some(endpoint.to_string()),
            prompt_tokens: prompt_tokens,
            completion_tokens: completion_tokens,
            cost: 0.0f64,
            status: Some(status.to_string()),
            tokens: None::<String>,
            meta: None::<String>,
        })
        .await?;
        merge_daily(provider, prompt_tokens, completion_tokens).await?;
        laravel::Result::Ok(())
    }
    .await;
    if let Err(e) = result {
        tracing::warn!("ghi usage thất bại: {}", e);
    }
}

/// `YYYY-MM-DD` (UTC) từ epoch — tính tay, không kéo crate date.
fn date_key_today() -> String {
    let epoch = crate::services::jwt::now_epoch();
    let days = (epoch / 86400) as i64;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}-{:02}-{:02}", y, m, d)
}

async fn merge_daily(provider: &str, prompt_tokens: i64, completion_tokens: i64) -> laravel::Result<()> {
    let date_key = date_key_today();
    let existing = UsageDaily::query()
        .filter(UsageDaily::date_key.eq(date_key.clone()))
        .first()
        .await?;
    let mut data: Value = existing
        .as_ref()
        .and_then(|row| serde_json::from_str(&row.data).ok())
        .unwrap_or(json!({}));
    let entry = data
        .as_object_mut()
        .map(|o| {
            o.entry(provider.to_string())
                .or_insert(json!({ "prompt_tokens": 0, "completion_tokens": 0, "requests": 0 }))
        })
        .cloned()
        .unwrap_or(json!({}));
    let mut entry = entry;
    entry["prompt_tokens"] = json!(entry["prompt_tokens"].as_i64().unwrap_or(0) + prompt_tokens);
    entry["completion_tokens"] = json!(entry["completion_tokens"].as_i64().unwrap_or(0) + completion_tokens);
    entry["requests"] = json!(entry["requests"].as_i64().unwrap_or(0) + 1);
    if let Some(obj) = data.as_object_mut() {
        obj.insert(provider.to_string(), entry);
    }
    match existing {
        Some(mut row) => {
            update!(row { data: data.to_string() }).await?;
        }
        None => {
            let _row: UsageDaily = create!(UsageDaily {
                date_key: date_key,
                data: data.to_string(),
            })
            .await?;
        }
    }
    Ok(())
}
