use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// Chi tiết request để chẩn đoán. Chỉ lưu nội dung đã cắt ngắn —
/// KHÔNG lưu header `Authorization` hay token.
#[model(table = "requestDetails")]
pub struct RequestDetail {
    pub id: String,
    pub timestamp: Timestamp,
    pub provider: Option<String>,
    pub model: Option<String>,
    #[serde(rename = "connectionId")]
    #[column("connectionId")]
    pub connection_id: Option<String>,
    pub status: Option<String>,
    pub data: String,
}

#[factory(RequestDetail)]
pub struct RequestDetailFactory;

impl RequestDetailFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<RequestDetail> {
        create!(RequestDetail {
            id: fake.uuid().to_string(),
            timestamp: laravel::now(),
            provider: Some("claude".to_string()),
            model: Some("claude-sonnet-5".to_string()),
            connection_id: None::<String>,
            status: Some("success".to_string()),
            data: "{}".to_string(),
        })
    }
}
