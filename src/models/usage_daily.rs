use laravel::model::{Faker, IntoCreate, create, factory, model};

/// Aggregate usage 1 ngày: 1 dòng / ngày, `data` là JSON.
/// Lệch nhỏ so với gốc: thêm cột `id` vì framework cần khóa chính đơn;
/// unique thật vẫn là `dateKey`.
#[model(table = "usageDaily")]
pub struct UsageDaily {
    pub id: i64,
    #[serde(rename = "dateKey")]
    #[column("dateKey")]
    pub date_key: String,
    pub data: String,
}

#[factory(UsageDaily)]
pub struct UsageDailyFactory;

impl UsageDailyFactory {
    fn definition(_fake: &mut Faker) -> impl IntoCreate<UsageDaily> {
        create!(UsageDaily {
            date_key: "2026-12-03".to_string(),
            data: "{}".to_string(),
        })
    }
}
