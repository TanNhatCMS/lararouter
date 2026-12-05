use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// Combo fallback: danh sách model thử lần lượt.
/// `models` là JSON array dạng `["provider/model", ...]`.
/// Strategy đọc từ `settings.comboStrategies`, không có cột riêng.
#[model(table = "combos")]
pub struct Combo {
    pub id: String,
    pub name: String,
    pub kind: Option<String>,
    pub models: String,
    #[serde(rename = "createdAt")]
    #[column("createdAt")]
    pub created_at: Timestamp,
    #[serde(rename = "updatedAt")]
    #[column("updatedAt")]
    pub updated_at: Timestamp,
}

#[factory(Combo)]
pub struct ComboFactory;

impl ComboFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Combo> {
        create!(Combo {
            id: fake.uuid().to_string(),
            name: fake.unique().word(),
            kind: Some("fallback".to_string()),
            models: "[]".to_string(),
        })
    }
}
