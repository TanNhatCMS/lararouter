use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::{Timestamp, ToSpan};

/// Một refresh token đã được cấp (vòng JWT 2-token).
/// `jti_hash` là SHA-256 hex của `jti` — không lưu token thô hay `jti` thô.
/// `revoked_at` NULL = còn hiệu lực.
#[model(table = "refresh_tokens")]
pub struct RefreshToken {
    pub id: i64,
    pub user_id: i64,
    pub jti_hash: String,
    pub sid: String,
    pub expires_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[factory(RefreshToken)]
pub struct RefreshTokenFactory;

impl RefreshTokenFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<RefreshToken> {
        create!(RefreshToken {
            user_id: fake.number(1..1000),
            jti_hash: format!("{}{}", fake.uuid().simple(), fake.uuid().simple()),
            sid: fake.uuid().to_string(),
            expires_at: fake.future(14.days()),
            revoked_at: None::<Timestamp>,
        })
    }
}
