use hmac::{Hmac, Mac};
use laravel::http::client;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::providers::{ProviderDef, find_provider};
use super::translator;

/// Lỗi upstream — dùng để quyết định fallback (theo
/// `open-sse/services/accountFallback.js`: retry khi 429/5xx hoặc lỗi
/// mạng; 4xx khác là lỗi thật, không retry).
#[derive(Debug, Clone)]
pub struct UpstreamError {
    pub status: u16,
    pub message: String,
}

impl UpstreamError {
    pub fn retryable(&self) -> bool {
        self.status == 429 || self.status >= 500 || self.status == 0
    }
}

impl std::fmt::Display for UpstreamError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "upstream {}: {}", self.status, self.message)
    }
}

impl std::error::Error for UpstreamError {}

/// Request đã chuẩn bị xong để gọi upstream: URL + header + body ở
/// format native của provider.
#[derive(Debug, Clone)]
pub struct PreparedRequest {
    pub provider_id: &'static str,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

/// Chuẩn bị request upstream từ body đã dịch sang format native.
/// `credentials` là JSON đã giải mã của connection (`data`).
pub fn prepare(
    provider: &'static ProviderDef,
    credentials: &Value,
    native_body: Value,
    model: &str,
) -> PreparedRequest {
    let api_key = credentials
        .get("apiKey")
        .or_else(|| credentials.get("api_key"))
        .or_else(|| credentials.get("accessToken"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    // Node tùy chỉnh (generic / Ollama tự host): `baseUrl` trong
    // credentials thắng registry URL. Dùng cho smoke test với mock
    // upstream local và cho endpoint OpenAI-compatible bất kỳ.
    let base_url = credentials
        .get("baseUrl")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| provider.base_url.to_string());
    match provider.id {
        "claude" => PreparedRequest {
            provider_id: provider.id,
            url: base_url.clone(),
            headers: vec![
                ("x-api-key".to_string(), api_key),
                ("anthropic-version".to_string(), "2023-06-01".to_string()),
                ("content-type".to_string(), "application/json".to_string()),
            ],
            body: native_body,
        },
        "codex" => PreparedRequest {
            provider_id: provider.id,
            url: base_url.clone(),
            headers: vec![
                ("authorization".to_string(), format!("Bearer {}", api_key)),
                ("content-type".to_string(), "application/json".to_string()),
            ],
            body: native_body,
        },
        "antigravity" => PreparedRequest {
            // F8: key KHÔNG nằm trong URL query nữa (key trong URL có
            // thể lọt vào log access/error của framework/proxy) — gửi
            // qua header `x-goog-api-key` như API Google chuẩn.
            // UNVERIFIED live: chưa test thật với Antigravity.
            provider_id: provider.id,
            url: format!("{}?alt=sse", base_url),
            headers: vec![
                ("content-type".to_string(), "application/json".to_string()),
                ("x-goog-api-key".to_string(), api_key),
            ],
            body: native_body,
        },
        "kiro" => {
            // SigV4 ký ở lúc gửi (cần timestamp tươi) — headers ký được
            // thêm trong `execute_*` qua `sign_kiro`.
            let _ = model;
            PreparedRequest {
                provider_id: provider.id,
                url: base_url.clone(),
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body: native_body,
            }
        }
        _ => PreparedRequest {
            provider_id: provider.id,
            url: base_url.clone(),
            headers: vec![
                ("authorization".to_string(), format!("Bearer {}", api_key)),
                ("content-type".to_string(), "application/json".to_string()),
            ],
            body: native_body,
        },
    }
}

/// Gọi upstream, buffer toàn bộ body, trả `(status, body_json)`.
/// Non-2xx -> `UpstreamError` kèm body text (cắt 2000 ký tự).
pub async fn execute_json(prepared: &PreparedRequest, credentials: &Value) -> Result<Value, UpstreamError> {
    let mut req = client::post(prepared.url.as_str());
    for (k, v) in &prepared.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    if prepared.provider_id == "kiro" {
        req = sign_kiro(req, credentials, &prepared.body);
    }
    let resp = req.json(prepared.body.clone()).await.map_err(|e| UpstreamError {
        status: 0,
        message: e.to_string(),
    })?;
    let status = resp.status().as_u16();
    let text = resp.text().to_string();
    if !(200..300).contains(&status) {
        let short: String = text.chars().take(2000).collect();
        return Err(UpstreamError { status, message: short });
    }
    serde_json::from_str(&text).map_err(|_| UpstreamError {
        status,
        message: "upstream trả JSON không hợp lệ".to_string(),
    })
}

/// Gọi Kiro non-stream (F2): Kiro trả AWS event-stream (binary),
/// không phải JSON — `execute_json` parse JSON sẽ luôn lỗi. Hàm này
/// đọc raw bytes, parse frame event-stream, rút text + usage rồi trả
/// `{content, usage:{input_tokens, output_tokens}}` cho router dịch
/// tiếp về format client. UNVERIFIED live (chưa có token Kiro thật).
pub async fn execute_kiro(prepared: &PreparedRequest, credentials: &Value) -> Result<Value, UpstreamError> {
    let mut req = client::post(prepared.url.as_str());
    for (k, v) in &prepared.headers {
        req = req.header(k.as_str(), v.as_str());
    }
    req = sign_kiro(req, credentials, &prepared.body);
    let resp = req.json(prepared.body.clone()).await.map_err(|e| UpstreamError {
        status: 0,
        message: e.to_string(),
    })?;
    let status = resp.status().as_u16();
    let bytes = resp.bytes().to_vec();
    if !(200..300).contains(&status) {
        let short: String = String::from_utf8_lossy(&bytes).chars().take(2000).collect();
        return Err(UpstreamError { status, message: short });
    }
    let (events, _) = parse_event_frames(&bytes);
    let mut text = String::new();
    let mut prompt_tokens = 0i64;
    let mut completion_tokens = 0i64;
    for (event_type, payload) in &events {
        if let Some((delta, _)) = kiro_event_to_delta(event_type, payload) {
            text.push_str(&delta);
        }
        if let Some(u) = payload.get("usage") {
            prompt_tokens = u.get("inputTokens").and_then(|v| v.as_i64()).unwrap_or(prompt_tokens);
            completion_tokens = u
                .get("outputTokens")
                .and_then(|v| v.as_i64())
                .unwrap_or(completion_tokens);
        }
    }
    Ok(json!({
        "content": text,
        "usage": { "input_tokens": prompt_tokens, "output_tokens": completion_tokens },
    }))
}

/// Dịch 1 event SSE thô của upstream sang data OpenAI SSE.
/// Trả `None` khi event không chứa delta (ping/metadata).
/// `data` là payload sau `data: ` (đã bỏ `[DONE]` ở caller).
pub fn translate_sse_event(provider_id: &str, data: &str, model: &str) -> Option<String> {
    if data.trim().is_empty() || data.trim() == "[DONE]" {
        return None;
    }
    let parsed: Value = serde_json::from_str(data).ok()?;
    match provider_id {
        "claude" => {
            // Claude SSE: content_block_delta / message_delta / message_stop.
            let event_type = parsed.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match event_type {
                "content_block_delta" => {
                    let text = parsed
                        .get("delta")
                        .and_then(|d| d.get("text"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    if text.is_empty() {
                        return None;
                    }
                    Some(openai_delta(model, text, None))
                }
                "message_delta" => {
                    if let Some(reason) = parsed
                        .get("delta")
                        .and_then(|d| d.get("stop_reason"))
                        .and_then(|v| v.as_str())
                    {
                        let fr = match reason {
                            "end_turn" => "stop",
                            "max_tokens" => "length",
                            "tool_use" => "tool_calls",
                            _ => "stop",
                        };
                        Some(openai_delta(model, "", Some(fr)))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        }
        "gemini" | "antigravity" => {
            let (text, _) = translator::gemini_text(&parsed);
            if text.is_empty() {
                return None;
            }
            Some(openai_delta(model, &text, None))
        }
        // F1: Codex trả Responses SSE: `response.output_text.delta`
        // -> OpenAI chunk; `response.completed` -> finish stop.
        // Usage nằm trong `response.usage` của event completed —
        // caller (v1 open_stream) đọc riêng từ raw event.
        "codex" => {
            let event_type = parsed.get("type").and_then(|v| v.as_str()).unwrap_or("");
            match event_type {
                "response.output_text.delta" => {
                    let text = parsed.get("delta").and_then(|v| v.as_str()).unwrap_or("");
                    if text.is_empty() {
                        None
                    } else {
                        Some(openai_delta(model, text, None))
                    }
                }
                "response.completed" => Some(openai_delta(model, "", Some("stop"))),
                _ => None,
            }
        }
        _ => Some(data.to_string()),
    }
}

fn openai_delta(model: &str, content: &str, finish_reason: Option<&str>) -> String {
    json!({
        "id": format!("chatcmpl-{}", uuid::Uuid::new_v4()),
        "object": "chat.completion.chunk",
        "created": crate::services::jwt::now_epoch(),
        "model": model,
        "choices": [{ "index": 0, "delta": { "role": "assistant", "content": content }, "finish_reason": finish_reason }],
    })
    .to_string()
}

/// Ký SigV4 cho Kiro — wrapper public dùng cho cả đường stream
/// (v1 handler ký lại request trước khi mở stream).
pub fn sign_kiro_request(req: client::PendingRequest, credentials: &Value, body: &Value) -> client::PendingRequest {
    sign_kiro(req, credentials, body)
}

/// Ký SigV4 cho Kiro (`runtime.us-east-1.kiro.dev`, service `kiro`).
/// UNVERIFIED live: chưa có tài khoản Kiro test để kiểm chứng chữ ký
/// thật — xem `thay-doi.md`. Header ký: host, x-amz-date,
/// x-amz-content-sha256, authorization.
fn sign_kiro(mut req: client::PendingRequest, credentials: &Value, body: &Value) -> client::PendingRequest {
    let access_key = credentials
        .get("accessKeyId")
        .or_else(|| credentials.get("access_key"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let secret_key = credentials
        .get("secretAccessKey")
        .or_else(|| credentials.get("secret_key"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let session_token = credentials
        .get("sessionToken")
        .or_else(|| credentials.get("session_token"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if access_key.is_empty() || secret_key.is_empty() {
        return req;
    }
    let body_bytes = body.to_string().into_bytes();
    let payload_hash = hex::encode(Sha256::digest(&body_bytes));
    let now = crate::services::jwt::now_epoch();
    let (date, datetime) = kiro_datetime(now);
    let scope = format!("{}/us-east-1/kiro/aws4_request", date);
    let canonical_headers = format!(
        "content-type:application/json\nhost:runtime.us-east-1.kiro.dev\nx-amz-content-sha256:{}\nx-amz-date:{}\n",
        payload_hash, datetime
    );
    let signed_headers = "content-type;host;x-amz-content-sha256;x-amz-date";
    let canonical_request = canonical_request(
        "POST",
        "/generateAssistantResponse",
        "",
        &canonical_headers,
        signed_headers,
        &payload_hash,
    );
    let signature = sigv4_signature(
        secret_key,
        &date,
        &datetime,
        "us-east-1",
        "kiro",
        &scope,
        &canonical_request,
    );
    let auth = format!(
        "AWS4-HMAC-SHA256 Credential={}/{}, SignedHeaders={}, Signature={}",
        access_key, scope, signed_headers, signature
    );
    req = req.header("x-amz-date", datetime.as_str());
    req = req.header("x-amz-content-sha256", payload_hash.as_str());
    req = req.header("authorization", auth.as_str());
    if !session_token.is_empty() {
        req = req.header("x-amz-security-token", session_token);
    }
    req
}

fn kiro_datetime(epoch: u64) -> (String, String) {
    // epoch -> YYYYMMDD + YYYYMMDDTHHMMSSZ, tính tay (không kéo crate date).
    let days = epoch / 86400;
    let secs = epoch % 86400;
    let (y, m, d) = civil_from_days(days as i64);
    let hh = secs / 3600;
    let mm = (secs % 3600) / 60;
    let ss = secs % 60;
    (
        format!("{:04}{:02}{:02}", y, m, d),
        format!("{:04}{:02}{:02}T{:02}{:02}{:02}Z", y, m, d, hh, mm, ss),
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("hmac key");
    mac.update(msg);
    mac.finalize().into_bytes().to_vec()
}

/// Dựng canonical request theo spec AWS SigV4:
/// `METHOD\nURI\nQUERY\nHEADERS\nSIGNED\nPAYLOAD_HASH`
/// — KHÔNG có newline cuối sau hashed payload (F2: code cũ thừa
/// 1 newline do placeholder `""` sau `\n`, làm chữ ký sai).
/// `canonical_headers` là khối header, mỗi header kết thúc bằng `\n`
/// (đã bao gồm newline phân cách với dòng signed headers).
pub fn canonical_request(
    method: &str,
    uri: &str,
    query: &str,
    canonical_headers: &str,
    signed_headers: &str,
    payload_hash: &str,
) -> String {
    format!("{method}\n{uri}\n{query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}")
}

/// Chữ ký SigV4 đầy đủ từ canonical request — tách riêng để test
/// được bằng test vector chuẩn của AWS (xem `tests/executors.rs`).
pub fn sigv4_signature(
    secret: &str,
    date: &str,
    datetime: &str,
    region: &str,
    service: &str,
    scope: &str,
    canonical_request: &str,
) -> String {
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{}\n{}\n{}",
        datetime,
        scope,
        hex::encode(Sha256::digest(canonical_request.as_bytes()))
    );
    let signing_key = signing_key(secret, date, region, service);
    hex::encode(hmac_sha256(&signing_key, string_to_sign.as_bytes()))
}

fn signing_key(secret: &str, date: &str, region: &str, service: &str) -> Vec<u8> {
    let k_date = hmac_sha256(format!("AWS4{}", secret).as_bytes(), date.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    hmac_sha256(&k_service, b"aws4_request")
}

/// Parse AWS event stream (binary) thành danh sách `(event_type, payload_json)`.
/// Frame: total_len u32be, headers_len u32be, prelude_crc u32be,
/// headers, payload, message_crc u32be. Header là TLV có type.
/// Trả cả phần dư chưa đủ 1 frame để caller giữ lại.
/// GIỚI HẠN (F14, chấp nhận ở MVP): không verify prelude/message
/// CRC; event lạ ngoài `assistantResponseEvent`/`messageStopEvent`
/// bị bỏ qua im lặng trong `kiro_event_to_delta`.
pub fn parse_event_frames(buf: &[u8]) -> (Vec<(String, Value)>, usize) {
    let mut events = Vec::new();
    let mut offset = 0usize;
    while buf.len() - offset >= 12 {
        let total = u32::from_be_bytes([buf[offset], buf[offset + 1], buf[offset + 2], buf[offset + 3]]) as usize;
        if total < 16 || buf.len() - offset < total {
            break;
        }
        let headers_len =
            u32::from_be_bytes([buf[offset + 4], buf[offset + 5], buf[offset + 6], buf[offset + 7]]) as usize;
        let headers_start = offset + 12;
        let headers_end = headers_start + headers_len;
        let payload_end = offset + total - 4;
        if headers_end > payload_end {
            break;
        }
        let event_type = parse_event_type(&buf[headers_start..headers_end]);
        let payload = &buf[headers_end..payload_end];
        if let Ok(v) = serde_json::from_slice::<Value>(payload) {
            events.push((event_type, v));
        }
        offset += total;
    }
    (events, offset)
}

fn parse_event_type(headers: &[u8]) -> String {
    // Header: name_len u8, name bytes, value_type u8 (7 = string), len u16be, value bytes.
    let mut i = 0usize;
    while i + 1 < headers.len() {
        let name_len = headers[i] as usize;
        i += 1;
        if i + name_len + 1 > headers.len() {
            break;
        }
        let name = String::from_utf8_lossy(&headers[i..i + name_len]).to_string();
        i += name_len;
        let vtype = headers[i];
        i += 1;
        if vtype == 7 {
            if i + 2 > headers.len() {
                break;
            }
            let len = u16::from_be_bytes([headers[i], headers[i + 1]]) as usize;
            i += 2;
            if i + len > headers.len() {
                break;
            }
            let value = String::from_utf8_lossy(&headers[i..i + len]).to_string();
            i += len;
            if name == ":event-type" || name == ":message-type" {
                return value;
            }
        } else {
            // Các type khác: bỏ qua theo độ dài kiểu (đủ cho header Kiro).
            match vtype {
                0 => i += 1,
                1 => i += 2,
                2 => i += 4,
                3 => i += 8,
                4 => {
                    if i + 4 > headers.len() {
                        break;
                    }
                    let len = u32::from_be_bytes([headers[i], headers[i + 1], headers[i + 2], headers[i + 3]]) as usize;
                    i += 4 + len;
                }
                5 => {
                    if i + 2 > headers.len() {
                        break;
                    }
                    let len = u16::from_be_bytes([headers[i], headers[i + 1]]) as usize;
                    i += 2 + len;
                }
                6 => i += 16,
                _ => break,
            }
        }
    }
    String::new()
}

/// Dịch 1 event Kiro (`assistantResponseEvent` có `content`, ...)
/// sang delta text OpenAI. `messageStopEvent` -> finish_reason stop.
pub fn kiro_event_to_delta(event_type: &str, payload: &Value) -> Option<(String, Option<&'static str>)> {
    match event_type {
        "assistantResponseEvent" => {
            let content = payload.get("content").and_then(|v| v.as_str()).unwrap_or("");
            if content.is_empty() {
                None
            } else {
                Some((content.to_string(), None))
            }
        }
        "messageStopEvent" => Some((String::new(), Some("stop"))),
        _ => None,
    }
}

pub fn provider_for(model: &str) -> Option<&'static ProviderDef> {
    let (provider, _) = super::providers::split_model_id(model);
    provider.and_then(find_provider)
}
