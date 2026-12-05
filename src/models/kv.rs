use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// Key-value store theo scope: `modelAliases`, `customModels`,
/// `pricing`, `disabledModels`. Lệch nhỏ so với gốc: thêm cột `id`
/// autoincrement vì framework cần khóa chính đơn; unique thật vẫn là
/// `(scope, key)` (xem migration).
#[model(table = "kv")]
pub struct Kv {
    pub id: i64,
    pub scope: String,
    pub key: String,
    pub value: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(Kv)]
pub struct KvFactory;

impl KvFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Kv> {
        create!(Kv {
            scope: "pricing".to_string(),
            key: fake.unique().word(),
            value: "{}".to_string(),
        })
    }
}
