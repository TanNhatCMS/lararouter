use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// Ledger usage: 1 dòng / request thành công (hoặc bị cắt giữa chừng).
/// MVP không prune ledger nên không cần bảng carryover.
#[model(table = "usageHistory")]
pub struct UsageHistory {
    pub id: i64,
    pub timestamp: Timestamp,
    pub provider: Option<String>,
    pub model: Option<String>,
    #[serde(rename = "connectionId")]
    #[column("connectionId")]
    pub connection_id: Option<String>,
    #[serde(rename = "apiKey")]
    #[column("apiKey")]
    pub api_key: Option<String>,
    pub endpoint: Option<String>,
    #[serde(rename = "promptTokens")]
    #[column("promptTokens")]
    pub prompt_tokens: i64,
    #[serde(rename = "completionTokens")]
    #[column("completionTokens")]
    pub completion_tokens: i64,
    pub cost: f64,
    pub status: Option<String>,
    pub tokens: Option<String>,
    pub meta: Option<String>,
}

#[factory(UsageHistory)]
pub struct UsageHistoryFactory;

impl UsageHistoryFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<UsageHistory> {
        create!(UsageHistory {
            timestamp: laravel::now(),
            provider: Some("claude".to_string()),
            model: Some("claude-sonnet-5".to_string()),
            connection_id: None::<String>,
            api_key: None::<String>,
            endpoint: Some("/v1/chat/completions".to_string()),
            prompt_tokens: 0,
            completion_tokens: 0,
            cost: 0.0,
            status: Some("success".to_string()),
            tokens: None::<String>,
            meta: None::<String>,
        })
    }
}
