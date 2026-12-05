use laravel::auth::Authenticated;
use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::respond;
use crate::models::{RequestDetail, UsageDaily, UsageHistory, User};

#[laravel::query]
pub struct HistoryQuery {
    #[default = 100]
    limit: i64,
}

/// GET /api/usage/history?limit=100 — ledger mới nhất trước.
pub async fn history(_user: Authenticated<User>, Query(q): Query<HistoryQuery>) -> respond::ApiResult {
    let limit: u64 = q.limit.clamp(1, 500) as u64;
    let rows = UsageHistory::query()
        .order_by(UsageHistory::id.desc())
        .limit(limit)
        .get()
        .await?;
    let list: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "timestamp": r.timestamp,
                "provider": r.provider,
                "model": r.model,
                "connectionId": r.connection_id,
                "endpoint": r.endpoint,
                "promptTokens": r.prompt_tokens,
                "completionTokens": r.completion_tokens,
                "cost": r.cost,
                "status": r.status,
            })
        })
        .collect();
    Ok(respond::ok(json!(list)))
}

/// GET /api/usage/stats — tổng token/request theo provider (30 ngày gần nhất).
pub async fn stats(_user: Authenticated<User>) -> respond::ApiResult {
    let rows = UsageHistory::query()
        .order_by(UsageHistory::id.desc())
        .limit(5000)
        .get()
        .await?;
    let mut by_provider: serde_json::Map<String, Value> = serde_json::Map::new();
    let mut total_prompt = 0i64;
    let mut total_completion = 0i64;
    for r in &rows {
        total_prompt += r.prompt_tokens;
        total_completion += r.completion_tokens;
        let entry = by_provider
            .entry(r.provider.clone().unwrap_or_else(|| "unknown".to_string()))
            .or_insert(json!({ "prompt_tokens": 0, "completion_tokens": 0, "requests": 0 }));
        entry["prompt_tokens"] = json!(entry["prompt_tokens"].as_i64().unwrap_or(0) + r.prompt_tokens);
        entry["completion_tokens"] = json!(entry["completion_tokens"].as_i64().unwrap_or(0) + r.completion_tokens);
        entry["requests"] = json!(entry["requests"].as_i64().unwrap_or(0) + 1);
    }
    Ok(respond::ok(json!({
        "total_prompt_tokens": total_prompt,
        "total_completion_tokens": total_completion,
        "total_requests": rows.len(),
        "by_provider": by_provider,
    })))
}

/// GET /api/usage/providers — tổng token/request theo provider
/// (giống `stats.by_provider`, tách riêng cho dashboard gốc).
pub async fn providers(_user: Authenticated<User>) -> respond::ApiResult {
    let rows = UsageHistory::query()
        .order_by(UsageHistory::id.desc())
        .limit(5000)
        .get()
        .await?;
    let mut by_provider: serde_json::Map<String, Value> = serde_json::Map::new();
    for r in &rows {
        let entry = by_provider
            .entry(r.provider.clone().unwrap_or_else(|| "unknown".to_string()))
            .or_insert(json!({ "prompt_tokens": 0, "completion_tokens": 0, "requests": 0 }));
        entry["prompt_tokens"] = json!(entry["prompt_tokens"].as_i64().unwrap_or(0) + r.prompt_tokens);
        entry["completion_tokens"] = json!(entry["completion_tokens"].as_i64().unwrap_or(0) + r.completion_tokens);
        entry["requests"] = json!(entry["requests"].as_i64().unwrap_or(0) + 1);
    }
    Ok(respond::ok(json!(by_provider)))
}

/// GET /api/usage/chart — aggregate ngày (usageDaily, 30 ngày gần nhất).
pub async fn chart(_user: Authenticated<User>) -> respond::ApiResult {
    let rows = UsageDaily::query()
        .order_by(UsageDaily::id.desc())
        .limit(30)
        .get()
        .await?;
    let list: Vec<Value> = rows
        .iter()
        .map(|r| {
            let data: Value = serde_json::from_str(&r.data).unwrap_or(json!({}));
            json!({ "date": r.date_key, "data": data })
        })
        .collect();
    Ok(respond::ok(json!(list)))
}

/// GET /api/usage/logs — request details chẩn đoán (nội dung đã cắt ngắn).
pub async fn logs(_user: Authenticated<User>) -> respond::ApiResult {
    let rows = RequestDetail::query()
        .order_by(RequestDetail::timestamp.desc())
        .limit(100)
        .get()
        .await?;
    let list: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "id": r.id,
                "timestamp": r.timestamp,
                "provider": r.provider,
                "model": r.model,
                "status": r.status,
                "data": serde_json::from_str::<Value>(&r.data).unwrap_or(json!({})),
            })
        })
        .collect();
    Ok(respond::ok(json!(list)))
}
