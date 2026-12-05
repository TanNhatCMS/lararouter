use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::json;

use crate::http::respond;
use crate::models::User;

/// CLI tools config (ke-hoach §5.2, CÂU HỎI #10): chỉ Claude Code +
/// Codex trong MVP. Endpoint trả nội dung config sẵn để user dán vào
/// file config của client — KHÔNG tự ghi đè file `~/.claude/` hay
/// `~/.codex/` của user (ghi đè settings hiện có là thao tác phá
/// hoại; xem thay-doi.md F3). Base URL trỏ về LaraRouter local
/// (port 20128); API key lấy ở trang Keys rồi thay vào chỗ `<KEY>`.
const BASE_URL: &str = "http://127.0.0.1:20128/v1";

/// GET /api/cli-tools — danh sách client MVP.
pub async fn index(_user: Authenticated<User>) -> respond::ApiResult {
    Ok(respond::ok(json!([
        {
            "id": "claude-code",
            "name": "Claude Code",
            "configFile": "~/.claude/settings.json",
            "description": "Đặt ANTHROPIC_BASE_URL trỏ về LaraRouter, dùng API key lr_… làm ANTHROPIC_AUTH_TOKEN.",
        },
        {
            "id": "codex",
            "name": "Codex",
            "configFile": "~/.codex/config.toml",
            "description": "Thêm model_provider lararouter trỏ về /v1/responses, dùng API key lr_… làm api_key.",
        },
    ])))
}

/// GET /api/cli-tools/{tool} — nội dung config cho client đó.
pub async fn show(_user: Authenticated<User>, Params(tool): Params<String>) -> respond::ApiResult {
    match tool.as_str() {
        "claude-code" => {
            let content = json!({
                "env": {
                    "ANTHROPIC_BASE_URL": BASE_URL,
                    "ANTHROPIC_AUTH_TOKEN": "<KEY>",
                    "ANTHROPIC_MODEL": "claude/claude-sonnet-5",
                    "ANTHROPIC_SMALL_FAST_MODEL": "claude/claude-haiku-4-5-20251001",
                },
            });
            Ok(respond::ok(json!({
                "id": "claude-code",
                "name": "Claude Code",
                "configFile": "~/.claude/settings.json",
                "format": "json",
                "content": content.to_string(),
                "instructions": "Tạo API key ở Dashboard → Keys, thay <KEY> bằng key đó, rồi merge mục env vào ~/.claude/settings.json (giữ nguyên các mục khác).",
            })))
        }
        "codex" => {
            let content = format!(
                "[model_providers.lararouter]\nname = \"LaraRouter\"\nbase_url = \"{}/responses\"\nwire_api = \"responses\"\n\n[profiles.lararouter]\nmodel_provider = \"lararouter\"\nmodel = \"codex/gpt-6.2-sol\"\n# Đặt CODEX_API_KEY=<KEY> (API key tạo ở Dashboard → Keys) rồi chạy: codex --profile lararouter\n",
                BASE_URL
            );
            Ok(respond::ok(json!({
                "id": "codex",
                "name": "Codex",
                "configFile": "~/.codex/config.toml",
                "format": "toml",
                "content": content,
                "instructions": "Tạo API key ở Dashboard → Keys, thêm đoạn trên vào ~/.codex/config.toml, đặt CODEX_API_KEY=<KEY> rồi chạy codex --profile lararouter.",
            })))
        }
        _ => Ok(respond::not_found(
            "CLI tool không hỗ trợ trong MVP (chỉ claude-code và codex).",
        )),
    }
}
