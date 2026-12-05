use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// Một kết nối provider (OAuth account / API key).
/// `data` là JSON đã mã hóa bằng `laravel::crypt` (AES-256) — xem
/// `services::credentials`. Không bao giờ lưu plaintext như gốc 9router.
#[model(table = "providerConnections")]
pub struct ProviderConnection {
    pub id: String,
    pub provider: String,
    #[serde(rename = "authType")]
    #[column("authType")]
    pub auth_type: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub priority: i64,
    #[serde(rename = "isActive")]
    #[column("isActive")]
    pub is_active: bool,
    #[serde(skip)]
    pub data: String,
    #[serde(rename = "lastUsedAt")]
    #[column("lastUsedAt")]
    pub last_used_at: Option<Timestamp>,
    #[serde(rename = "consecutiveUseCount")]
    #[column("consecutiveUseCount")]
    pub consecutive_use_count: i64,
    #[serde(rename = "createdAt")]
    #[column("createdAt")]
    pub created_at: Timestamp,
    #[serde(rename = "updatedAt")]
    #[column("updatedAt")]
    pub updated_at: Timestamp,
}

#[factory(ProviderConnection)]
pub struct ProviderConnectionFactory;

impl ProviderConnectionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ProviderConnection> {
        create!(ProviderConnection {
            id: fake.uuid().to_string(),
            provider: "claude".to_string(),
            auth_type: "api_key".to_string(),
            name: None::<String>,
            email: None::<String>,
            priority: 0,
            is_active: true,
            data: "{}".to_string(),
            last_used_at: None::<Timestamp>,
            consecutive_use_count: 0,
        })
    }
}
