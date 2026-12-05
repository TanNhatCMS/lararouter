use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, ToSpan};

/// Một `jti` access token đã bị thu hồi (logout).
#[model(table = "jwt_blacklist")]
pub struct JwtBlacklist {
    pub id: i64,
    pub jti: String,
    pub user_id: i64,
    pub expires_at: Timestamp,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(JwtBlacklist)]
pub struct JwtBlacklistFactory;

impl JwtBlacklistFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<JwtBlacklist> {
        create!(JwtBlacklist {
            jti: fake.uuid().to_string(),
            user_id: fake.number(1..1000),
            expires_at: fake.future(14.days()),
        })
    }
}
