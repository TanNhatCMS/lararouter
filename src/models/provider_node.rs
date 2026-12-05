use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// Custom provider node (OpenAI/Anthropic-compatible endpoint tự khai).
/// `data` là JSON đã mã hóa bằng `laravel::crypt`.
#[model(table = "providerNodes")]
pub struct ProviderNode {
    pub id: String,
    #[serde(rename = "type")]
    #[column("type")]
    pub node_type: Option<String>,
    pub name: Option<String>,
    #[serde(skip)]
    pub data: String,
    #[serde(rename = "createdAt")]
    #[column("createdAt")]
    pub created_at: Timestamp,
    #[serde(rename = "updatedAt")]
    #[column("updatedAt")]
    pub updated_at: Timestamp,
}

#[factory(ProviderNode)]
pub struct ProviderNodeFactory;

impl ProviderNodeFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ProviderNode> {
        create!(ProviderNode {
            id: fake.uuid().to_string(),
            node_type: Some("openai".to_string()),
            name: None::<String>,
            data: "{}".to_string(),
        })
    }
}
