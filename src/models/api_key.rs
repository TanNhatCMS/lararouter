use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// API key cho `/v1` (kiểu 9router `9r_...`, ở đây tiền tố `lr_`).
/// `key` chỉ lưu SHA-256 hex — không lưu key thô. Key đầy đủ chỉ được
/// trả về đúng 1 lần lúc tạo.
#[model(table = "apiKeys")]
pub struct ApiKey {
    pub id: String,
    #[serde(skip)]
    pub key: String,
    pub name: Option<String>,
    #[serde(rename = "machineId")]
    #[column("machineId")]
    pub machine_id: Option<String>,
    #[serde(rename = "isActive")]
    #[column("isActive")]
    pub is_active: bool,
    #[serde(rename = "accessRestricted")]
    #[column("accessRestricted")]
    pub access_restricted: bool,
    #[serde(rename = "accessAllow")]
    #[column("accessAllow")]
    pub access_allow: Option<String>,
    #[serde(rename = "createdAt")]
    #[column("createdAt")]
    pub created_at: Timestamp,
}

#[factory(ApiKey)]
pub struct ApiKeyFactory;

impl ApiKeyFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ApiKey> {
        create!(ApiKey {
            id: fake.uuid().to_string(),
            key: fake.uuid().simple().to_string(),
            name: None::<String>,
            machine_id: None::<String>,
            is_active: true,
            access_restricted: false,
            access_allow: None::<String>,
        })
    }
}
