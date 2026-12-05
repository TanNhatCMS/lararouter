use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

/// Proxy pool. MVP chỉ CRUD bảng, CHƯA dùng để route (tính năng
/// thunderkex, cherry-pick sau MVP).
#[model(table = "proxyPools")]
pub struct ProxyPool {
    pub id: String,
    #[serde(rename = "isActive")]
    #[column("isActive")]
    pub is_active: bool,
    #[serde(rename = "testStatus")]
    #[column("testStatus")]
    pub test_status: Option<String>,
    #[serde(skip)]
    pub data: String,
    #[serde(rename = "createdAt")]
    #[column("createdAt")]
    pub created_at: Timestamp,
    #[serde(rename = "updatedAt")]
    #[column("updatedAt")]
    pub updated_at: Timestamp,
}

#[factory(ProxyPool)]
pub struct ProxyPoolFactory;

impl ProxyPoolFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ProxyPool> {
        create!(ProxyPool {
            id: fake.uuid().to_string(),
            is_active: true,
            test_status: None::<String>,
            data: "{}".to_string(),
        })
    }
}
