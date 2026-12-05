//! Unit test cho bộ dịch định dạng (không cần app/database).
use app::services::translator::{
    Format, ResponsesStreamState, claude_to_openai_response, detect_format, openai_response_to_responses,
    openai_to_claude, openai_to_responses, responses_request_to_chat, responses_to_openai,
};
use serde_json::json;

#[test]
fn detect_openai_chat_completions() {
    let v = json!({"model": "x", "messages": [{"role": "user", "content": "hi"}]});
    assert_eq!(detect_format(&v), Format::OpenAi);
}

#[test]
fn detect_claude_messages() {
    // Claude: có `system` + message dùng content block.
    let v = json!({
        "model": "x",
        "system": "Bạn là trợ lý.",
        "messages": [{"role": "user", "content": [{"type": "text", "text": "hi"}]}],
        "max_tokens": 100,
    });
    assert_eq!(detect_format(&v), Format::Claude);
}

#[test]
fn openai_to_claude_keeps_text_and_system() {
    let body = json!({
        "model": "claude/claude-sonnet-5",
        "messages": [
            {"role": "system", "content": "Bạn là trợ lý."},
            {"role": "user", "content": "Chào"},
        ],
        "max_tokens": 500,
        "temperature": 0.5,
    });
    let out = openai_to_claude(&body, "claude/claude-sonnet-5");
    // system ra dạng content block của Claude (hợp lệ theo API).
    assert_eq!(out["system"][0]["text"], json!("Bạn là trợ lý."));
    assert_eq!(out["messages"][0]["role"], "user");
    assert_eq!(out["max_tokens"], 500);
}

#[test]
fn openai_to_responses_uses_input_and_instructions() {
    // F1: chat -> Responses: system thành instructions, user thành
    // input item, tool call thành function_call.
    let body = json!({
        "model": "codex/gpt-6.2-sol",
        "messages": [
            {"role": "system", "content": "Bạn là trợ lý."},
            {"role": "user", "content": "Chào"},
            {"role": "assistant", "content": "", "tool_calls": [
                {"id": "call_1", "type": "function", "function": {"name": "read", "arguments": "{\"path\": \"/tmp/x\"}"}},
            ]},
            {"role": "tool", "tool_call_id": "call_1", "content": "nội dung file"},
        ],
        "temperature": 0.5,
    });
    let out = openai_to_responses(&body, "gpt-6.2-sol");
    assert_eq!(out["model"], "gpt-6.2-sol");
    assert_eq!(out["instructions"], "Bạn là trợ lý.");
    assert_eq!(out["input"][0]["type"], "message");
    assert_eq!(out["input"][0]["content"][0]["type"], "input_text");
    assert_eq!(out["input"][0]["content"][0]["text"], "Chào");
    assert_eq!(out["input"][1]["type"], "function_call");
    assert_eq!(out["input"][1]["name"], "read");
    assert_eq!(out["input"][2]["type"], "function_call_output");
    assert_eq!(out["input"][2]["output"], "nội dung file");
}

#[test]
fn responses_request_to_chat_roundtrip() {
    // F1: Responses request -> chat -> Responses request giữ đủ nội dung.
    let resp = json!({
        "model": "gpt-6.2-sol",
        "instructions": "Bạn là trợ lý.",
        "input": [
            {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "Chào"}]},
        ],
    });
    let chat = responses_request_to_chat(&resp);
    assert_eq!(chat["messages"][0]["role"], "system");
    assert_eq!(chat["messages"][1]["content"], "Chào");
    let back = openai_to_responses(&chat, "gpt-6.2-sol");
    assert_eq!(back["instructions"], "Bạn là trợ lý.");
    assert_eq!(back["input"][0]["content"][0]["text"], "Chào");
}

#[test]
fn responses_response_to_openai_and_back() {
    // F1: Responses response -> chat completion (text không rỗng,
    // usage đúng) -> Responses response.
    let resp = json!({
        "id": "resp_1",
        "object": "response",
        "status": "completed",
        "model": "gpt-6.2-sol",
        "output": [
            {"type": "message", "role": "assistant", "content": [{"type": "output_text", "text": "Xin chào"}]},
            {"type": "function_call", "call_id": "call_2", "name": "read", "arguments": "{}"},
        ],
        "usage": {"input_tokens": 10, "output_tokens": 5, "total_tokens": 15},
    });
    let chat = responses_to_openai(&resp, "gpt-6.2-sol");
    assert_eq!(chat["choices"][0]["message"]["content"], "Xin chào");
    assert_eq!(chat["choices"][0]["finish_reason"], "tool_calls");
    assert_eq!(chat["usage"]["prompt_tokens"], 10);
    assert_eq!(chat["usage"]["completion_tokens"], 5);
    let back = openai_response_to_responses(&chat, "gpt-6.2-sol");
    assert_eq!(back["object"], "response");
    assert_eq!(back["output"][0]["content"][0]["text"], "Xin chào");
    assert_eq!(back["output"][1]["type"], "function_call");
    assert_eq!(back["usage"]["input_tokens"], 10);
}

#[test]
fn responses_stream_state_emits_created_then_deltas_then_completed() {
    // N1: OpenAI chunk -> event Responses đúng thứ tự, text tích lũy,
    // usage lấy từ chunk finish.
    let mut state = ResponsesStreamState::new("codex/gpt-6.2-sol");
    let first = state.push_openai_chunk(&json!({
        "choices": [{ "delta": { "content": "Xin chào " }, "finish_reason": null }],
    }));
    assert_eq!(first.len(), 4); // created + item.added + part.added + delta
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&first[0]).unwrap()["type"],
        "response.created"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&first[1]).unwrap()["type"],
        "response.output_item.added"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&first[3]).unwrap()["type"],
        "response.output_text.delta"
    );
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&first[3]).unwrap()["delta"],
        "Xin chào "
    );
    let second = state.push_openai_chunk(&json!({
        "choices": [{ "delta": { "content": "từ Codex." }, "finish_reason": null }],
    }));
    assert_eq!(second.len(), 1);
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&second[0]).unwrap()["delta"],
        "từ Codex."
    );
    let last = state.push_openai_chunk(&json!({
        "choices": [{ "delta": {}, "finish_reason": "stop" }],
        "usage": { "prompt_tokens": 7, "completion_tokens": 3 },
    }));
    assert_eq!(last.len(), 1);
    let completed = serde_json::from_str::<serde_json::Value>(&last[0]).unwrap();
    assert_eq!(completed["type"], "response.completed");
    assert_eq!(completed["response"]["status"], "completed");
    assert_eq!(
        completed["response"]["output"][0]["content"][0]["text"],
        "Xin chào từ Codex."
    );
    assert_eq!(completed["response"]["usage"]["input_tokens"], 7);
    assert_eq!(completed["response"]["usage"]["output_tokens"], 3);
    // finish() lần 2 không phát thêm event.
    assert!(state.finish().is_empty());
}

#[test]
fn responses_stream_state_finish_without_text_still_completes() {
    // Upstream kết thúc không chunk finish: finish() vẫn đóng stream
    // bằng completed (text rỗng), không mất event mở đầu.
    let mut state = ResponsesStreamState::new("generic/gpt-test");
    let events = state.finish();
    assert_eq!(events.len(), 4); // created + item.added + part.added + completed
    let completed = serde_json::from_str::<serde_json::Value>(&events[3]).unwrap();
    assert_eq!(completed["type"], "response.completed");
    assert_eq!(completed["response"]["output"][0]["content"][0]["text"], "");
    assert!(state.finish().is_empty());
    // Sau khi completed, push_text không phát thêm event.
    assert!(state.push_text("muộn").is_empty());
}

#[test]
fn claude_response_to_openai_maps_tool_use() {
    let body = json!({
        "content": [
            {"type": "text", "text": "Kết quả"},
            {"type": "tool_use", "id": "toolu_1", "name": "read", "input": {"path": "/tmp/x"}},
        ],
        "usage": {"input_tokens": 10, "output_tokens": 5},
        "stop_reason": "tool_use",
    });
    let out = claude_to_openai_response(&body, "claude/claude-sonnet-5");
    let msg = &out["choices"][0]["message"];
    assert_eq!(msg["role"], "assistant");
    assert_eq!(msg["content"], "Kết quả");
    assert_eq!(msg["tool_calls"][0]["function"]["name"], "read");
    assert_eq!(out["choices"][0]["finish_reason"], "tool_calls");
    assert_eq!(out["usage"]["prompt_tokens"], 10);
}
