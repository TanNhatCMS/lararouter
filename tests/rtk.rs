//! Unit test cho RTK token saver.
use app::services::rtk::{compress_messages, compress_text};
use serde_json::json;

#[test]
fn short_text_is_not_compressed() {
    assert_eq!(compress_text("ngắn"), None);
}

#[test]
fn diff_block_is_collapsed() {
    let mut text = String::from("start\n");
    for i in 0..60 {
        text.push_str(&format!("- old line {i}\n"));
    }
    text.push_str("end\n");
    let out = compress_text(&text);
    assert!(out.is_some());
    let (compressed, saved) = out.unwrap();
    assert!(compressed.len() < text.len());
    assert!(saved > 0);
}

#[test]
fn long_log_lines_are_collapsed() {
    let line = "a".repeat(600);
    let text = format!("{line}\n{line}\n{line}\n");
    let out = compress_text(&text);
    assert!(out.is_some());
    assert!(out.unwrap().0.len() < text.len());
}

#[test]
fn error_messages_are_never_compressed() {
    let mut body = json!([{"role": "user", "content": [{"type": "error", "error": "boom"}]}]);
    let stats = compress_messages(&mut body);
    assert_eq!(stats.compressed_messages, 0);
    assert_eq!(stats.saved_chars, 0);
}

#[test]
fn compress_never_empties_or_grows() {
    let text = "x".repeat(5000);
    if let Some((out, _)) = compress_text(&text) {
        assert!(!out.is_empty());
        assert!(out.len() <= text.len());
    }
}
