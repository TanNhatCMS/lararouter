use serde_json::{Value, json};

/// Dịch format request/response giữa OpenAI, Claude, Gemini, Kiro và
/// OpenAI Responses. Port theo `open-sse/translator/` của 9router —
/// chỉ các cặp MVP cần (§2.2 ke-hoach): OpenAI↔Claude, OpenAI↔Gemini,
/// OpenAI→Kiro, Kiro→OpenAI, OpenAI→Responses. Tool calling, thinking
/// và reasoning được giữ qua các field tương đương; field nào không có
/// tương đương thì bỏ (ghi chú trong `thay-doi.md` nếu lệch).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    OpenAi,
    OpenAiResponses,
    Claude,
    Gemini,
    Kiro,
}

/// Nhận diện format theo shape body. CHỈ dùng cho test / tiện ích:
/// pipeline thật phân biệt format theo endpoint gọi
/// (`/v1/chat/completions` vs `/v1/messages` vs `/v1/responses`),
/// không dựa vào body (xem `thay-doi.md` #7).
pub fn detect_format(body: &Value) -> Format {
    if body.get("input").is_some() || body.get("instructions").is_some() {
        return Format::OpenAiResponses;
    }
    if body.get("system").is_some()
        && body.get("messages").is_some()
        && body["messages"].as_array().is_some_and(|m| {
            m.iter().any(|msg| {
                msg.get("content").is_some_and(|c| {
                    c.as_array().is_some_and(|parts| {
                        parts
                            .iter()
                            .any(|p| p.get("type").and_then(|t| t.as_str()) == Some("text"))
                    })
                })
            })
        })
    {
        return Format::Claude;
    }
    if body.get("contents").is_some() {
        return Format::Gemini;
    }
    if body.get("conversationState").is_some() {
        return Format::Kiro;
    }
    Format::OpenAi
}

fn openai_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(str::to_string))
            .collect::<Vec<_>>()
            .join(""),
        _ => String::new(),
    }
}

/// OpenAI messages -> Claude messages + system.
pub fn openai_to_claude(body: &Value, model: &str) -> Value {
    let mut system: Vec<Value> = Vec::new();
    let mut messages: Vec<Value> = Vec::new();
    if let Some(arr) = body.get("messages").and_then(|m| m.as_array()) {
        for msg in arr {
            let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("user");
            match role {
                "system" => system
                    .push(json!({ "type": "text", "text": openai_text(msg.get("content").unwrap_or(&Value::Null)) })),
                "tool" => {
                    messages.push(json!({
                        "role": "user",
                        "content": [{ "type": "tool_result", "tool_use_id": msg.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or(""), "content": openai_text(msg.get("content").unwrap_or(&Value::Null)) }]
                    }));
                }
                "assistant" => {
                    let mut content: Vec<Value> = Vec::new();
                    let text = openai_text(msg.get("content").unwrap_or(&Value::Null));
                    if !text.is_empty() {
                        content.push(json!({ "type": "text", "text": text }));
                    }
                    if let Some(calls) = msg.get("tool_calls").and_then(|c| c.as_array()) {
                        for call in calls {
                            content.push(json!({
                                "type": "tool_use",
                                "id": call.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                                "name": call.get("function").and_then(|f| f.get("name")).and_then(|v| v.as_str()).unwrap_or(""),
                                "input": serde_json::from_str::<Value>(call.get("function").and_then(|f| f.get("arguments")).and_then(|v| v.as_str()).unwrap_or("{}")).unwrap_or(json!({})),
                            }));
                        }
                    }
                    messages.push(json!({ "role": "assistant", "content": content }));
                }
                _ => messages.push(json!({
                    "role": "user",
                    "content": [{ "type": "text", "text": openai_text(msg.get("content").unwrap_or(&Value::Null)) }]
                })),
            }
        }
    }
    let mut out = json!({
        "model": model,
        "messages": messages,
        "max_tokens": body.get("max_tokens").or_else(|| body.get("max_completion_tokens")).cloned().unwrap_or(json!(4096)),
        "stream": body.get("stream").cloned().unwrap_or(json!(false)),
    });
    if !system.is_empty() {
        out["system"] = Value::Array(system);
    }
    if let Some(t) = body.get("temperature") {
        out["temperature"] = t.clone();
    }
    if let Some(tools) = body.get("tools") {
        out["tools"] = translate_openai_tools_to_claude(tools);
    }
    out
}

fn translate_openai_tools_to_claude(tools: &Value) -> Value {
    let arr = tools.as_array().cloned().unwrap_or_default();
    Value::Array(
        arr.iter()
            .filter_map(|t| {
                let f = t.get("function")?;
                Some(json!({
                    "name": f.get("name"),
                    "description": f.get("description"),
                    "input_schema": f.get("parameters").cloned().unwrap_or(json!({ "type": "object" })),
                }))
            })
            .collect(),
    )
}

/// Claude messages -> OpenAI messages.
pub fn claude_to_openai(body: &Value, model: &str) -> Value {
    let mut messages: Vec<Value> = Vec::new();
    if let Some(system) = body.get("system") {
        let text = match system {
            Value::String(s) => s.clone(),
            Value::Array(parts) => parts
                .iter()
                .filter_map(|p| p.get("text").and_then(|t| t.as_str()).map(str::to_string))
                .collect::<Vec<_>>()
                .join("\n"),
            _ => String::new(),
        };
        if !text.is_empty() {
            messages.push(json!({ "role": "system", "content": text }));
        }
    }
    if let Some(arr) = body.get("messages").and_then(|m| m.as_array()) {
        for msg in arr {
            let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("user");
            let content = msg.get("content").unwrap_or(&Value::Null);
            match content {
                Value::String(s) => messages.push(json!({ "role": role, "content": s })),
                Value::Array(parts) => {
                    let mut text = String::new();
                    let mut tool_calls: Vec<Value> = Vec::new();
                    let mut tool_results: Vec<Value> = Vec::new();
                    for part in parts {
                        match part.get("type").and_then(|t| t.as_str()) {
                            Some("text") => {
                                if let Some(t) = part.get("text").and_then(|v| v.as_str()) {
                                    text.push_str(t);
                                }
                            }
                            Some("tool_use") => tool_calls.push(json!({
                                "id": part.get("id"),
                                "type": "function",
                                "function": {
                                    "name": part.get("name"),
                                    "arguments": part.get("input").map(|v| v.to_string()).unwrap_or_else(|| "{}".to_string()),
                                }
                            })),
                            Some("tool_result") => {
                                let c = part.get("content").map(|v| match v {
                                    Value::String(s) => s.clone(),
                                    other => other.to_string(),
                                }).unwrap_or_default();
                                tool_results.push(json!({
                                    "role": "tool",
                                    "tool_call_id": part.get("tool_use_id"),
                                    "content": c,
                                }));
                            }
                            _ => {}
                        }
                    }
                    if !tool_results.is_empty() {
                        messages.extend(tool_results);
                    } else {
                        let mut m = json!({ "role": role, "content": text });
                        if !tool_calls.is_empty() {
                            m["tool_calls"] = Value::Array(tool_calls);
                        }
                        messages.push(m);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = json!({
        "model": model,
        "messages": messages,
        "stream": body.get("stream").cloned().unwrap_or(json!(false)),
    });
    if let Some(t) = body.get("max_tokens") {
        out["max_tokens"] = t.clone();
    }
    if let Some(t) = body.get("temperature") {
        out["temperature"] = t.clone();
    }
    if let Some(tools) = body.get("tools") {
        out["tools"] = Value::Array(
            tools
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .map(|t| {
                    json!({
                        "type": "function",
                        "function": {
                            "name": t.get("name"),
                            "description": t.get("description"),
                            "parameters": t.get("input_schema").cloned().unwrap_or(json!({ "type": "object" })),
                        }
                    })
                })
                .collect(),
        );
    }
    out
}

/// OpenAI -> Gemini `contents`.
pub fn openai_to_gemini(body: &Value, model: &str) -> Value {
    let mut contents: Vec<Value> = Vec::new();
    let mut system_instruction: Option<Value> = None;
    if let Some(arr) = body.get("messages").and_then(|m| m.as_array()) {
        for msg in arr {
            let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("user");
            let text = openai_text(msg.get("content").unwrap_or(&Value::Null));
            match role {
                "system" => {
                    system_instruction = Some(json!({ "parts": [{ "text": text }] }));
                }
                "assistant" => contents.push(json!({ "role": "model", "parts": [{ "text": text }] })),
                _ => contents.push(json!({ "role": "user", "parts": [{ "text": text }] })),
            }
        }
    }
    let mut out = json!({ "model": model, "contents": contents });
    if let Some(s) = system_instruction {
        out["system_instruction"] = s;
    }
    let mut gen_cfg: Value = json!({});
    if let Some(t) = body.get("temperature") {
        gen_cfg["temperature"] = t.clone();
    }
    if let Some(t) = body.get("max_tokens").or_else(|| body.get("max_completion_tokens")) {
        gen_cfg["maxOutputTokens"] = t.clone();
    }
    out["generationConfig"] = gen_cfg;
    out
}

/// Gemini response -> OpenAI chat completion (non-stream).
pub fn gemini_to_openai(body: &Value, model: &str) -> Value {
    let (text, finish) = gemini_text(body);
    let usage = body.get("usageMetadata").cloned().unwrap_or(json!({}));
    json!({
        "id": format!("chatcmpl-{}", uuid::Uuid::new_v4()),
        "object": "chat.completion",
        "created": chrono_epoch(),
        "model": model,
        "choices": [{ "index": 0, "message": { "role": "assistant", "content": text }, "finish_reason": finish }],
        "usage": {
            "prompt_tokens": usage.get("promptTokenCount").cloned().unwrap_or(json!(0)),
            "completion_tokens": usage.get("candidatesTokenCount").cloned().unwrap_or(json!(0)),
            "total_tokens": usage.get("totalTokenCount").cloned().unwrap_or(json!(0)),
        },
    })
}

pub fn gemini_text(body: &Value) -> (String, &'static str) {
    let mut text = String::new();
    let mut finish = "stop";
    if let Some(cands) = body.get("candidates").and_then(|c| c.as_array())
        && let Some(c) = cands.first()
    {
        if let Some(parts) = c.get("content").and_then(|c| c.get("parts")).and_then(|p| p.as_array()) {
            for p in parts {
                if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                    text.push_str(t);
                }
            }
        }
        if let Some(r) = c.get("finishReason").and_then(|v| v.as_str()) {
            finish = match r {
                "STOP" => "stop",
                "MAX_TOKENS" => "length",
                "SAFETY" => "content_filter",
                _ => "stop",
            };
        }
    }
    (text, finish)
}

/// Claude response -> OpenAI chat completion (non-stream).
pub fn claude_to_openai_response(body: &Value, model: &str) -> Value {
    let mut text = String::new();
    let mut tool_calls: Vec<Value> = Vec::new();
    if let Some(arr) = body.get("content").and_then(|c| c.as_array()) {
        for part in arr {
            match part.get("type").and_then(|t| t.as_str()) {
                Some("text") => {
                    if let Some(t) = part.get("text").and_then(|v| v.as_str()) {
                        text.push_str(t);
                    }
                }
                Some("tool_use") => tool_calls.push(json!({
                    "id": part.get("id"),
                    "type": "function",
                    "function": {
                        "name": part.get("name"),
                        "arguments": part.get("input").map(|v| v.to_string()).unwrap_or_else(|| "{}".to_string()),
                    }
                })),
                _ => {}
            }
        }
    }
    let usage = body.get("usage").cloned().unwrap_or(json!({}));
    let mut message = json!({ "role": "assistant", "content": text });
    let has_tools = !tool_calls.is_empty();
    if has_tools {
        message["tool_calls"] = Value::Array(tool_calls);
    }
    json!({
        "id": format!("chatcmpl-{}", uuid::Uuid::new_v4()),
        "object": "chat.completion",
        "created": chrono_epoch(),
        "model": model,
        "choices": [{ "index": 0, "message": message, "finish_reason": if has_tools { "tool_calls" } else { "stop" } }],
        "usage": {
            "prompt_tokens": usage.get("input_tokens").cloned().unwrap_or(json!(0)),
            "completion_tokens": usage.get("output_tokens").cloned().unwrap_or(json!(0)),
            "total_tokens": json!(usage.get("input_tokens").and_then(|v| v.as_i64()).unwrap_or(0) + usage.get("output_tokens").and_then(|v| v.as_i64()).unwrap_or(0)),
        },
    })
}

/// OpenAI -> Kiro `conversationState` (legacy `generateAssistantResponse`).
/// Theo `open-sse/executors/kiro.js` + `kiroCreateResponse.js`: body gồm
/// `conversationState.currentMessage.userInputMessage` và
/// `conversationState.history`. Tool calls được bọc qua tool `tool_call`
/// của Kiro — MVP chỉ chuyển text + history, tool calling qua Kiro
/// được ghi `UNVERIFIED` cho tới khi test live.
pub fn openai_to_kiro(body: &Value, model: &str) -> Value {
    let mut history: Vec<Value> = Vec::new();
    let mut current_text = String::new();
    if let Some(arr) = body.get("messages").and_then(|m| m.as_array()) {
        for msg in arr {
            let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("user");
            let text = openai_text(msg.get("content").unwrap_or(&Value::Null));
            match role {
                "system" => history.push(json!({
                    "userInputMessage": {
                        "content": text,
                        "userInputMessageContext": { "tools": [] },
                        "origin": "AI",
                    }
                })),
                "assistant" => history.push(json!({
                    "assistantResponseMessage": { "content": text }
                })),
                _ => {
                    // Message user cuối cùng làm currentMessage, còn lại vào history.
                    history.push(json!({
                        "userInputMessage": {
                            "content": text,
                            "userInputMessageContext": { "tools": [] },
                            "origin": "AI",
                        }
                    }));
                }
            }
        }
    }
    if let Some(last) = history.pop() {
        current_text = last
            .get("userInputMessage")
            .and_then(|m| m.get("content"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        if current_text.is_empty()
            && let Some(c) = last
                .get("assistantResponseMessage")
                .and_then(|m| m.get("content"))
                .and_then(|v| v.as_str())
        {
            current_text = c.to_string();
        }
    }
    // Tools của client (nếu có) gắn vào currentMessage context.
    let mut tools: Vec<Value> = Vec::new();
    if let Some(arr) = body.get("tools").and_then(|t| t.as_array()) {
        for t in arr {
            if let Some(f) = t.get("function") {
                tools.push(json!({
                    "toolSpecification": {
                        "name": f.get("name"),
                        "description": f.get("description"),
                        "inputSchema": { "json": f.get("parameters").cloned().unwrap_or(json!({ "type": "object" })) },
                    }
                }));
            }
        }
    }
    json!({
        "conversationState": {
            "currentMessage": {
                "userInputMessage": {
                    "content": current_text,
                    "userInputMessageContext": { "tools": tools },
                    "origin": "AI",
                }
            },
            "history": history,
            "chatTriggerType": "MANUAL",
        },
        "profileArn": "",
        "modelId": model,
    })
}

/// OpenAI chat completions -> OpenAI Responses API request.
/// Responses dùng `input` (string hoặc array item) thay cho
/// `messages`, và `instructions` thay cho message `system`.
/// Tool calls: assistant `tool_calls` -> item `function_call`,
/// message `tool` -> item `function_call_output`.
pub fn openai_to_responses(body: &Value, model: &str) -> Value {
    let mut instructions: Vec<String> = Vec::new();
    let mut input: Vec<Value> = Vec::new();
    if let Some(arr) = body.get("messages").and_then(|m| m.as_array()) {
        for msg in arr {
            let role = msg.get("role").and_then(|r| r.as_str()).unwrap_or("user");
            let text = openai_text(msg.get("content").unwrap_or(&Value::Null));
            match role {
                "system" => instructions.push(text),
                "assistant" => {
                    if !text.is_empty() {
                        input.push(json!({
                            "type": "message", "role": "assistant",
                            "content": [{ "type": "output_text", "text": text }],
                        }));
                    }
                    if let Some(calls) = msg.get("tool_calls").and_then(|c| c.as_array()) {
                        for call in calls {
                            input.push(json!({
                                "type": "function_call",
                                "call_id": call.get("id").and_then(|v| v.as_str()).unwrap_or(""),
                                "name": call.get("function").and_then(|f| f.get("name")).and_then(|v| v.as_str()).unwrap_or(""),
                                "arguments": call.get("function").and_then(|f| f.get("arguments")).and_then(|v| v.as_str()).unwrap_or("{}"),
                            }));
                        }
                    }
                }
                "tool" => {
                    input.push(json!({
                        "type": "function_call_output",
                        "call_id": msg.get("tool_call_id").and_then(|v| v.as_str()).unwrap_or(""),
                        "output": text,
                    }));
                }
                _ => {
                    input.push(json!({
                        "type": "message", "role": role,
                        "content": [{ "type": "input_text", "text": text }],
                    }));
                }
            }
        }
    }
    if let Some(ins) = body.get("instructions").and_then(|v| v.as_str()) {
        instructions.push(ins.to_string());
    }
    let mut out = json!({ "model": model, "input": input });
    if !instructions.is_empty() {
        out["instructions"] = Value::String(instructions.join("\n"));
    }
    if let Some(t) = body.get("temperature") {
        out["temperature"] = t.clone();
    }
    if let Some(t) = body.get("max_tokens").or_else(|| body.get("max_completion_tokens")) {
        out["max_output_tokens"] = t.clone();
    }
    if let Some(t) = body.get("stream") {
        out["stream"] = t.clone();
    }
    if let Some(tools) = body.get("tools").and_then(|t| t.as_array()) {
        out["tools"] = Value::Array(
            tools
                .iter()
                .filter_map(|t| {
                    let f = t.get("function")?;
                    Some(json!({
                        "type": "function",
                        "name": f.get("name"),
                        "description": f.get("description"),
                        "parameters": f.get("parameters").cloned().unwrap_or(json!({ "type": "object" })),
                    }))
                })
                .collect(),
        );
    }
    out
}

/// OpenAI Responses API request -> OpenAI chat completions request
/// (`input` -> `messages`, `instructions` -> message `system`).
pub fn responses_request_to_chat(body: &Value) -> Value {
    let mut messages: Vec<Value> = Vec::new();
    if let Some(instructions) = body.get("instructions").and_then(|v| v.as_str()) {
        messages.push(json!({ "role": "system", "content": instructions }));
    }
    match body.get("input") {
        Some(Value::String(s)) => messages.push(json!({ "role": "user", "content": s })),
        Some(Value::Array(items)) => {
            for item in items {
                match item.get("type").and_then(|v| v.as_str()) {
                    Some("function_call_output") => {
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": item.get("call_id"),
                            "content": item.get("output").and_then(|v| v.as_str()).unwrap_or(""),
                        }));
                    }
                    Some("function_call") => {
                        messages.push(json!({
                            "role": "assistant",
                            "content": "",
                            "tool_calls": [{
                                "id": item.get("call_id"),
                                "type": "function",
                                "function": {
                                    "name": item.get("name"),
                                    "arguments": item.get("arguments").and_then(|v| v.as_str()).unwrap_or("{}"),
                                },
                            }],
                        }));
                    }
                    _ => {
                        if let Some(content) = item.get("content").and_then(|c| c.as_array()) {
                            let text: String = content
                                .iter()
                                .filter_map(|p| p.get("text").and_then(|v| v.as_str()).map(str::to_string))
                                .collect::<Vec<_>>()
                                .join("");
                            let role = item.get("role").and_then(|v| v.as_str()).unwrap_or("user");
                            messages.push(json!({ "role": role, "content": text }));
                        }
                    }
                }
            }
        }
        _ => {}
    }
    let mut out = json!({ "model": body.get("model"), "messages": messages });
    if let Some(t) = body.get("temperature") {
        out["temperature"] = t.clone();
    }
    if let Some(t) = body.get("max_output_tokens") {
        out["max_tokens"] = t.clone();
    }
    out
}

/// OpenAI Responses API response -> OpenAI chat completion.
/// `output[]`: item `message` -> text, item `function_call` -> tool_calls.
pub fn responses_to_openai(body: &Value, model: &str) -> Value {
    let mut text = String::new();
    let mut tool_calls: Vec<Value> = Vec::new();
    if let Some(arr) = body.get("output").and_then(|o| o.as_array()) {
        for item in arr {
            match item.get("type").and_then(|t| t.as_str()) {
                Some("message") => {
                    if let Some(parts) = item.get("content").and_then(|c| c.as_array()) {
                        for p in parts {
                            if let Some(t) = p.get("text").and_then(|v| v.as_str()) {
                                text.push_str(t);
                            }
                        }
                    }
                }
                Some("function_call") => tool_calls.push(json!({
                    "id": item.get("call_id"),
                    "type": "function",
                    "function": {
                        "name": item.get("name"),
                        "arguments": item.get("arguments").and_then(|v| v.as_str()).unwrap_or("{}"),
                    },
                })),
                _ => {}
            }
        }
    }
    let usage = body.get("usage").cloned().unwrap_or(json!({}));
    let mut message = json!({ "role": "assistant", "content": text });
    let has_tools = !tool_calls.is_empty();
    if has_tools {
        message["tool_calls"] = Value::Array(tool_calls);
    }
    json!({
        "id": format!("chatcmpl-{}", uuid::Uuid::new_v4()),
        "object": "chat.completion",
        "created": chrono_epoch(),
        "model": model,
        "choices": [{ "index": 0, "message": message, "finish_reason": if has_tools { "tool_calls" } else { "stop" } }],
        "usage": {
            "prompt_tokens": usage.get("input_tokens").cloned().unwrap_or(json!(0)),
            "completion_tokens": usage.get("output_tokens").cloned().unwrap_or(json!(0)),
            "total_tokens": usage.get("total_tokens").cloned().unwrap_or(json!(0)),
        },
    })
}

/// OpenAI chat completion -> OpenAI Responses API response.
pub fn openai_response_to_responses(body: &Value, model: &str) -> Value {
    let choice = body.get("choices").and_then(|c| c.as_array()).and_then(|a| a.first());
    let text = choice
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let mut output: Vec<Value> = Vec::new();
    if !text.is_empty() {
        output.push(json!({
            "type": "message", "role": "assistant",
            "content": [{ "type": "output_text", "text": text }],
        }));
    }
    if let Some(calls) = choice
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("tool_calls"))
        .and_then(|t| t.as_array())
    {
        for call in calls {
            output.push(json!({
                "type": "function_call",
                "call_id": call.get("id"),
                "name": call.get("function").and_then(|f| f.get("name")),
                "arguments": call.get("function").and_then(|f| f.get("arguments")).and_then(|v| v.as_str()).unwrap_or("{}"),
            }));
        }
    }
    let usage = body.get("usage").cloned().unwrap_or(json!({}));
    json!({
        "id": format!("resp_{}", uuid::Uuid::new_v4()),
        "object": "response",
        "created_at": chrono_epoch(),
        "status": "completed",
        "model": model,
        "output": output,
        "usage": {
            "input_tokens": usage.get("prompt_tokens").cloned().unwrap_or(json!(0)),
            "output_tokens": usage.get("completion_tokens").cloned().unwrap_or(json!(0)),
            "total_tokens": usage.get("total_tokens").cloned().unwrap_or(json!(0)),
        },
    })
}

/// OpenAI chat completion -> Claude Messages API response.
pub fn openai_chat_to_claude_response(body: &Value, model: &str) -> Value {
    let choice = body.get("choices").and_then(|c| c.as_array()).and_then(|a| a.first());
    let text = choice
        .and_then(|c| c.get("message"))
        .and_then(|m| m.get("content"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let usage = body.get("usage").cloned().unwrap_or(json!({}));
    json!({
        "id": body.get("id").cloned().unwrap_or(json!("msg_1")),
        "type": "message",
        "role": "assistant",
        "model": model,
        "content": [{ "type": "text", "text": text }],
        "stop_reason": "end_turn",
        "usage": {
            "input_tokens": usage.get("prompt_tokens").cloned().unwrap_or(json!(0)),
            "output_tokens": usage.get("completion_tokens").cloned().unwrap_or(json!(0)),
        },
    })
}

fn chrono_epoch() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Trạng thái chuyển 1 stream chat (OpenAI chunk / text delta) sang
/// stream OpenAI Responses API (`/v1/responses`, N1).
/// Thứ tự event đúng hợp đồng Responses: `response.created` ->
/// `response.output_item.added` -> `response.content_part.added` ->
/// `response.output_text.delta`* -> `response.completed`, rồi caller
/// gửi `[DONE]`. Provider native Responses (Codex) KHÔNG đi qua đây —
/// event của nó đã đúng shape, handler passthrough trực tiếp.
pub struct ResponsesStreamState {
    pub response_id: String,
    pub created_at: u64,
    pub model: String,
    pub text: String,
    pub started: bool,
    pub completed: bool,
    pub prompt_tokens: i64,
    pub completion_tokens: i64,
}

impl ResponsesStreamState {
    pub fn new(model: &str) -> Self {
        Self {
            response_id: format!("resp_{}", uuid::Uuid::new_v4()),
            created_at: chrono_epoch(),
            model: model.to_string(),
            text: String::new(),
            started: false,
            completed: false,
            prompt_tokens: 0,
            completion_tokens: 0,
        }
    }

    fn response_obj(&self, status: &str) -> Value {
        json!({
            "id": self.response_id,
            "object": "response",
            "status": status,
            "model": self.model,
            "created_at": self.created_at,
            "output": [],
        })
    }

    fn start_events(&mut self) -> Vec<String> {
        self.started = true;
        vec![
            json!({ "type": "response.created", "response": self.response_obj("in_progress") }).to_string(),
            json!({
                "type": "response.output_item.added",
                "output_index": 0,
                "item": { "type": "message", "id": "msg_0", "role": "assistant", "content": [] },
            })
            .to_string(),
            json!({
                "type": "response.content_part.added",
                "item_id": "msg_0",
                "output_index": 0,
                "content_index": 0,
                "part": { "type": "output_text", "text": "" },
            })
            .to_string(),
        ]
    }

    /// Đẩy 1 đoạn text (vd delta từ Kiro event-stream) -> các event
    /// Responses tương ứng (mở đầu stream ở lần đầu).
    pub fn push_text(&mut self, text: &str) -> Vec<String> {
        if self.completed {
            return Vec::new();
        }
        let mut out = Vec::new();
        if !self.started {
            out.extend(self.start_events());
        }
        if !text.is_empty() {
            self.text.push_str(text);
            out.push(
                json!({
                    "type": "response.output_text.delta",
                    "item_id": "msg_0",
                    "output_index": 0,
                    "content_index": 0,
                    "delta": text,
                })
                .to_string(),
            );
        }
        out
    }

    /// Đẩy 1 chunk OpenAI chat completion -> các event Responses.
    /// Đọc `choices[0].delta.content`, `finish_reason` và `usage`
    /// (nếu chunk cuối kèm usage).
    pub fn push_openai_chunk(&mut self, chunk: &Value) -> Vec<String> {
        if self.completed {
            return Vec::new();
        }
        if let Some(u) = chunk.get("usage") {
            self.prompt_tokens = u
                .get("prompt_tokens")
                .and_then(|v| v.as_i64())
                .unwrap_or(self.prompt_tokens);
            self.completion_tokens = u
                .get("completion_tokens")
                .and_then(|v| v.as_i64())
                .unwrap_or(self.completion_tokens);
        }
        let choice = chunk.get("choices").and_then(|c| c.as_array()).and_then(|a| a.first());
        let delta = choice
            .and_then(|c| c.get("delta"))
            .and_then(|d| d.get("content"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let finish = choice.and_then(|c| c.get("finish_reason")).and_then(|v| v.as_str());
        let mut out = self.push_text(delta);
        if finish.is_some() {
            out.extend(self.finish());
        }
        out
    }

    /// Đóng stream bằng `response.completed` (text đã tích lũy +
    /// usage). Gọi khi upstream kết thúc mà không có chunk finish
    /// (vd mock generic chỉ gửi 2 chunk text rồi `[DONE]`). Lũy thừa:
    /// gọi lần 2 trả rỗng.
    pub fn finish(&mut self) -> Vec<String> {
        if self.completed {
            return Vec::new();
        }
        let mut out = Vec::new();
        if !self.started {
            out.extend(self.start_events());
        }
        self.completed = true;
        let mut response = self.response_obj("completed");
        response["output"] = json!([{
            "type": "message", "id": "msg_0", "role": "assistant",
            "content": [{ "type": "output_text", "text": self.text }],
        }]);
        response["usage"] = json!({
            "input_tokens": self.prompt_tokens,
            "output_tokens": self.completion_tokens,
            "total_tokens": self.prompt_tokens + self.completion_tokens,
        });
        out.push(json!({ "type": "response.completed", "response": response }).to_string());
        out
    }
}
