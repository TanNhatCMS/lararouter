//! Unit test cho executor Kiro + SigV4 (không cần app/database).
use app::services::executors::{canonical_request, kiro_event_to_delta, parse_event_frames, sigv4_signature};
use serde_json::json;

#[test]
fn sigv4_canonical_request_has_no_trailing_newline() {
    // F2: canonical request KHÔNG có newline cuối sau hashed payload.
    let cr = canonical_request(
        "POST",
        "/generateAssistantResponse",
        "",
        "content-type:application/json\nhost:runtime.us-east-1.kiro.dev\nx-amz-content-sha256:abc\nx-amz-date:20261204T000000Z\n",
        "content-type;host;x-amz-content-sha256;x-amz-date",
        "abc",
    );
    assert!(!cr.ends_with('\n'), "canonical request thừa newline cuối: {cr:?}");
    assert_eq!(
        cr,
        "POST\n/generateAssistantResponse\n\ncontent-type:application/json\nhost:runtime.us-east-1.kiro.dev\nx-amz-content-sha256:abc\nx-amz-date:20261204T000000Z\n\ncontent-type;host;x-amz-content-sha256;x-amz-date\nabc"
    );
}

#[test]
fn sigv4_aws_official_test_vector() {
    // F2: test vector chuẩn của AWS (SigV4 docs, request ListUsers):
    // secret `wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY`, ngày 20150830.
    // Canonical request + chữ ký đã kiểm chứng độc lập bằng Python
    // (hashlib/hmac) trước khi viết test này.
    let cr = canonical_request(
        "GET",
        "/",
        "Action=ListUsers&Version=2010-05-08",
        "content-type:application/x-www-form-urlencoded; charset=utf-8\nhost:iam.amazonaws.com\nx-amz-date:20150830T123600Z\n",
        "content-type;host;x-amz-date",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    );
    assert_eq!(
        cr,
        "GET\n/\nAction=ListUsers&Version=2010-05-08\ncontent-type:application/x-www-form-urlencoded; charset=utf-8\nhost:iam.amazonaws.com\nx-amz-date:20150830T123600Z\n\ncontent-type;host;x-amz-date\ne3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    let sig = sigv4_signature(
        "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY",
        "20150830",
        "20150830T123600Z",
        "us-east-1",
        "iam",
        "20150830/us-east-1/iam/aws4_request",
        &cr,
    );
    assert_eq!(sig, "5d672d79c15b13162d9279b0855cfba6789a8edb4c82c400e06b5924a6f2b5d7");
}

/// Dựng 1 frame AWS event-stream: prelude + header `:event-type` + payload JSON.
fn event_frame(event_type: &str, payload: &serde_json::Value) -> Vec<u8> {
    let payload_bytes = payload.to_string().into_bytes();
    let mut headers = Vec::new();
    headers.push(11u8); // len(":event-type")
    headers.extend_from_slice(b":event-type");
    headers.push(7u8); // string
    headers.extend_from_slice(&(event_type.len() as u16).to_be_bytes());
    headers.extend_from_slice(event_type.as_bytes());
    let total = 12 + headers.len() + payload_bytes.len() + 4;
    let mut frame = Vec::new();
    frame.extend_from_slice(&(total as u32).to_be_bytes());
    frame.extend_from_slice(&(headers.len() as u32).to_be_bytes());
    frame.extend_from_slice(&0u32.to_be_bytes()); // prelude CRC (parser không verify)
    frame.extend_from_slice(&headers);
    frame.extend_from_slice(&payload_bytes);
    frame.extend_from_slice(&0u32.to_be_bytes()); // message CRC
    frame
}

#[test]
fn kiro_event_frames_parse_content_and_usage() {
    // F2: non-stream Kiro buffer event-stream rồi rút text + usage —
    // frame giả lập 1 assistantResponseEvent + 1 messageStopEvent.
    let mut buf = event_frame(
        "assistantResponseEvent",
        &json!({"content": "Xin chào", "usage": {"inputTokens": 10, "outputTokens": 5}}),
    );
    buf.extend_from_slice(&event_frame("messageStopEvent", &json!({})));
    let (events, consumed) = parse_event_frames(&buf);
    assert_eq!(consumed, buf.len());
    assert_eq!(events.len(), 2);
    let (text, finish) = kiro_event_to_delta(&events[0].0, &events[0].1).unwrap();
    assert_eq!(text, "Xin chào");
    assert_eq!(finish, None);
    assert_eq!(events[0].1["usage"]["inputTokens"], json!(10));
    assert_eq!(events[0].1["usage"]["outputTokens"], json!(5));
    let (_, finish) = kiro_event_to_delta(&events[1].0, &events[1].1).unwrap();
    assert_eq!(finish, Some("stop"));
}
