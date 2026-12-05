use laravel::auth::Authenticated;
use laravel::db::{self, col};
use laravel::model::{create, update};
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::{respond, serialize, validate};
use crate::models::{Combo, User};

/// GET /api/combos
pub async fn index(_user: Authenticated<User>) -> respond::ApiResult {
    let combos = Combo::query().get().await?;
    let list: Vec<Value> = combos.iter().map(serialize::combo_json).collect();
    Ok(respond::ok(json!(list)))
}

/// POST /api/combos — `models` là array `["provider/model", ...]`.
pub async fn store(_user: Authenticated<User>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let name = match validate::required_str(&body, "name") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let models = body.get("models").cloned().unwrap_or(json!([]));
    if !models.is_array() {
        return Ok(respond::bad_request("Trường models phải là mảng."));
    }
    if Combo::query().filter(Combo::name.eq(name.clone())).count().await? > 0 {
        return Ok(respond::bad_request("Tên combo đã tồn tại."));
    }
    let combo: Combo = create!(Combo {
        id: uuid::Uuid::new_v4().to_string(),
        name: name,
        kind: validate::as_str(&body, "kind").map(str::to_string),
        models: models.to_string(),
    })
    .await?;
    Ok(respond::ok(serialize::combo_json(&combo)))
}

/// DELETE /api/combos/:id
pub async fn destroy(_user: Authenticated<User>, Params(id): Params<String>) -> respond::ApiResult {
    let deleted = db::table("combos").filter(col("id").eq(id)).delete().await?;
    if deleted == 0 {
        return Ok(respond::not_found("Không tìm thấy combo."));
    }
    Ok(respond::message_only("Đã xóa combo."))
}

/// Preset combo có sẵn (ke-hoach §5.2): danh sách model cố định,
/// user apply để tạo combo thật.
const PRESETS: &[(&str, &str, &[&str])] = &[
    (
        "fallback-3-tier",
        "Fallback 3 tầng: Claude -> GLM -> Groq",
        &["claude/claude-sonnet-5", "glm/glm-5", "groq/llama-3.3-70b-versatile"],
    ),
    (
        "cheap-first",
        "Rẻ trước: Groq -> DeepSeek -> GLM",
        &["groq/llama-3.3-70b-versatile", "deepseek/deepseek-chat", "glm/glm-5"],
    ),
    (
        "kiro-free",
        "Kiro free tier: Sonnet -> Haiku -> DeepSeek qua Kiro",
        &["kiro/claude-sonnet-4.5", "kiro/claude-haiku-4.5", "kiro/deepseek-3.2"],
    ),
];

/// GET /api/combos/presets
pub async fn presets(_user: Authenticated<User>) -> respond::ApiResult {
    let list: Vec<Value> = PRESETS
        .iter()
        .map(|(id, desc, models)| json!({ "id": id, "description": desc, "models": models }))
        .collect();
    Ok(respond::ok(json!(list)))
}

/// POST /api/combos/presets/{preset} — tạo combo từ preset.
/// Body tùy chọn `{name}` (mặc định = tên preset).
pub async fn presets_apply(
    _user: Authenticated<User>,
    Params(preset): Params<String>,
    request: Request,
) -> respond::ApiResult {
    let Some((_, _, models)) = PRESETS.iter().find(|(id, _, _)| *id == preset) else {
        return Ok(respond::not_found("Không tìm thấy preset."));
    };
    let body = validate::body(&request).await;
    let name = validate::as_str(&body, "name").unwrap_or(&preset).to_string();
    if Combo::query().filter(Combo::name.eq(name.clone())).count().await? > 0 {
        return Ok(respond::bad_request("Tên combo đã tồn tại."));
    }
    let combo: Combo = create!(Combo {
        id: uuid::Uuid::new_v4().to_string(),
        name: name,
        kind: Some("fallback".to_string()),
        models: json!(models).to_string(),
    })
    .await?;
    Ok(respond::ok(serialize::combo_json(&combo)))
}

/// PUT /api/combos/:id — cập nhật models/kind.
pub async fn update(_user: Authenticated<User>, Params(id): Params<String>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let Some(mut combo) = Combo::query().filter(Combo::id.eq(id)).first().await? else {
        return Ok(respond::not_found("Không tìm thấy combo."));
    };
    let Some(models) = body.get("models") else {
        return Ok(respond::bad_request("Không có trường nào để cập nhật."));
    };
    let now: laravel::time::Timestamp = laravel::now().into();
    update!(combo {
        models: models.to_string(),
        updated_at: now
    })
    .await?;
    Ok(respond::ok(serialize::combo_json(&combo)))
}
