use serde_json::Value;

/// RTK token saver — port theo `open-sse/rtk/` của 9router.
/// Áp dụng trên source-format body TRƯỚC khi dịch (xem `router.rs`).
///
/// Luật an toàn (giữ nguyên từ gốc):
/// - Không nén khi `is_error=true` (giữ nguyên error trace).
/// - Không trả rỗng, không trả dài hơn input.
/// - Chỉ nén khi kích thước trong `[MIN_COMPRESS_SIZE, RAW_CAP]`.
/// - Chỉ filter nào match mới nén.
///
/// MVP chỉ làm filter nén (git diff / git status / grep / directory
/// listing / log). Caveman/Ponytail/Headroom system-prompt injection
/// không làm trong MVP.
pub const MIN_COMPRESS_SIZE: usize = 512;
pub const RAW_CAP: usize = 200_000;

#[derive(Debug, Clone, Default)]
pub struct RtkStats {
    pub compressed_messages: usize,
    pub saved_chars: usize,
}

/// Nén một chuỗi tool output. Trả `None` nếu không nên nén.
pub fn compress_text(input: &str) -> Option<(String, usize)> {
    if input.len() < MIN_COMPRESS_SIZE || input.len() > RAW_CAP {
        return None;
    }
    let compressed = apply_filters(input);
    if compressed.is_empty() || compressed.len() >= input.len() {
        return None;
    }
    let saved = input.len() - compressed.len();
    Some((compressed, saved))
}

fn apply_filters(input: &str) -> String {
    let mut out = compress_diff(input);
    out = compress_grep(&out);
    out = compress_listing(&out);
    out = compress_log(&out);
    out
}

/// git diff: giữ header + hunk header, gộp các dòng context dài thành
/// `... N dòng giống nhau ...`, cắt dòng quá dài.
fn compress_diff(input: &str) -> String {
    if !input.contains("diff --git") && !input.contains("@@ ") {
        return input.to_string();
    }
    let mut lines: Vec<String> = Vec::new();
    let mut run: usize = 0;
    let flush_run = |lines: &mut Vec<String>, run: &mut usize| {
        if *run >= 3 {
            lines.push(format!("... {} dòng context không đổi ...", *run));
        } else {
            for _ in 0..*run {
                lines.push(" ".to_string());
            }
        }
        *run = 0;
    };
    for line in input.lines() {
        if line.starts_with("diff --git")
            || line.starts_with("@@")
            || line.starts_with("+++")
            || line.starts_with("---")
            || line.starts_with("index ")
        {
            flush_run(&mut lines, &mut run);
            lines.push(truncate_line(line));
        } else if line.starts_with(' ') && !line.trim().is_empty() {
            run += 1;
        } else {
            flush_run(&mut lines, &mut run);
            lines.push(truncate_line(line));
        }
    }
    flush_run(&mut lines, &mut run);
    lines.join("\n")
}

/// grep: giữ tối đa 50 match đầu + đếm số match còn lại.
fn compress_grep(input: &str) -> String {
    let lines: Vec<&str> = input.lines().collect();
    if lines.len() <= 60 {
        return input.to_string();
    }
    // Chỉ coi là output grep khi đa số dòng có dạng `path:line:match`.
    let grep_like = lines
        .iter()
        .filter(|l| l.contains(':') && l.split(':').count() >= 2)
        .count();
    if grep_like * 2 < lines.len() {
        return input.to_string();
    }
    let mut kept: Vec<&str> = lines.iter().take(50).copied().collect();
    kept.push("...");
    let mut out = kept.join("\n");
    out.push_str(&format!("\n... còn {} dòng match ...", lines.len() - 50));
    out
}

/// Directory listing: gộp các dòng chỉ là tên file thành 1 dòng CSV.
fn compress_listing(input: &str) -> String {
    let lines: Vec<&str> = input.lines().collect();
    if lines.len() < 10 {
        return input.to_string();
    }
    let file_like = lines
        .iter()
        .filter(|l| {
            let t = l.trim();
            !t.is_empty() && !t.contains(' ') && (t.contains('.') || t.contains('/'))
        })
        .count();
    if file_like * 2 < lines.len() {
        return input.to_string();
    }
    let names: Vec<&str> = lines.iter().map(|l| l.trim()).filter(|t| !t.is_empty()).collect();
    format!("{} file: {}", names.len(), names.join(", "))
}

/// Log: bỏ các dòng trùng nhau liên tiếp, giữ số lần lặp.
fn compress_log(input: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut prev: Option<&str> = None;
    let mut count = 0usize;
    for line in input.lines() {
        if Some(line) == prev {
            count += 1;
        } else {
            if count > 1 {
                if let Some(p) = prev {
                    out.push(format!("{} (x{} lần)", p, count + 1));
                }
            } else if let Some(p) = prev {
                out.push(p.to_string());
            }
            prev = Some(line);
            count = 0;
        }
    }
    if count > 1 {
        if let Some(p) = prev {
            out.push(format!("{} (x{} lần)", p, count + 1));
        }
    } else if let Some(p) = prev {
        out.push(p.to_string());
    }
    out.join("\n")
}

fn truncate_line(line: &str) -> String {
    if line.chars().count() > 300 {
        format!(
            "{}... (cắt, còn {} ký tự)",
            line.chars().take(300).collect::<String>(),
            line.chars().count() - 300
        )
    } else {
        line.to_string()
    }
}

/// Nén tool output trong body OpenAI/Claude/Responses/Kiro.
/// Trả `(body_mới, stats)`. Body không đổi khi không có gì nén được.
pub fn compress_messages(body: &mut Value) -> RtkStats {
    let mut stats = RtkStats::default();
    // OpenAI: messages[].role == "tool" hoặc assistant tool_calls output.
    if let Some(messages) = body.get_mut("messages").and_then(|m| m.as_array_mut()) {
        for msg in messages.iter_mut() {
            let is_tool = msg.get("role").and_then(|r| r.as_str()) == Some("tool");
            let is_error = msg
                .get("content")
                .is_some_and(|c| c.as_str().map(|s| s.contains("\"is_error\": true")).unwrap_or(false));
            if !is_tool || is_error {
                continue;
            }
            if let Some(content) = msg.get_mut("content")
                && let Some(s) = content.as_str().map(str::to_string)
                && let Some((compressed, saved)) = compress_text(&s)
            {
                *content = Value::String(compressed);
                stats.compressed_messages += 1;
                stats.saved_chars += saved;
            }
        }
    }
    // Claude: messages[].content[] type == "tool_result".
    if let Some(messages) = body.get_mut("messages").and_then(|m| m.as_array_mut()) {
        for msg in messages.iter_mut() {
            if let Some(parts) = msg.get_mut("content").and_then(|c| c.as_array_mut()) {
                for part in parts.iter_mut() {
                    let is_result = part.get("type").and_then(|t| t.as_str()) == Some("tool_result");
                    let is_error = part.get("is_error").and_then(|v| v.as_bool()).unwrap_or(false);
                    if !is_result || is_error {
                        continue;
                    }
                    if let Some(content) = part.get_mut("content") {
                        match content {
                            Value::String(s) => {
                                if let Some((compressed, saved)) = compress_text(s) {
                                    *content = Value::String(compressed);
                                    stats.compressed_messages += 1;
                                    stats.saved_chars += saved;
                                }
                            }
                            Value::Array(items) => {
                                for item in items.iter_mut() {
                                    if let Some(t) = item.get_mut("text").and_then(|v| v.as_str()).map(str::to_string)
                                        && let Some((compressed, saved)) = compress_text(&t)
                                    {
                                        *item.get_mut("text").unwrap() = Value::String(compressed);
                                        stats.compressed_messages += 1;
                                        stats.saved_chars += saved;
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
    stats
}
