use laravel::model::{Faker, IntoCreate, create, factory, model};

/// Settings: single-row `id = 1`, `data` là JSON.
#[model(table = "settings")]
pub struct Settings {
    pub id: i64,
    pub data: String,
}

#[factory(Settings)]
pub struct SettingsFactory;

impl SettingsFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<Settings> {
        create!(Settings {
            id: 1,
            data: "{}".to_string(),
        })
    }
}
