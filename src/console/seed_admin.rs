use laravel::console::{Console, command};
use laravel::model::create;

use crate::models::User;

/// Tạo admin dashboard đầu tiên (hoặc cập nhật mật khẩu admin có sẵn).
/// Mật khẩu lấy từ env `SEED_ADMIN_PASSWORD` — bắt buộc, không hardcode.
/// Email admin: `SEED_ADMIN_EMAIL` (mặc định `admin@lararouter.local`).
#[command("lararouter:seed-admin")]
async fn seed_admin(console: &mut Console) -> laravel::Result<()> {
    let password = std::env::var("SEED_ADMIN_PASSWORD").unwrap_or_default();
    if password.is_empty() {
        console.error("Chưa đặt SEED_ADMIN_PASSWORD — không tạo được admin.");
        return Ok(());
    }
    if password.len() < 8 {
        console.error("SEED_ADMIN_PASSWORD phải có ít nhất 8 ký tự.");
        return Ok(());
    }
    let email = std::env::var("SEED_ADMIN_EMAIL").unwrap_or_else(|_| "admin@lararouter.local".to_string());
    let existing = User::query().filter(User::email.eq(email.clone())).first().await?;
    match existing {
        Some(user) => {
            let hashed = laravel::hash::make(&laravel::hash::Password::from(password.as_str())).await?;
            laravel::db::table("users")
                .filter(laravel::db::col("id").eq(user.id))
                .update(laravel::db::values! {
                    password: hashed,
                })
                .await?;
            console.line(format!("Đã cập nhật mật khẩu admin ({}).", email));
        }
        None => {
            let user: User = create!(User {
                name: "Admin".to_string(),
                email: email.clone(),
                password: password.as_str(),
                is_admin: true,
            })
            .await?;
            console.line(format!("Đã tạo admin id={} ({}).", user.id, email));
        }
    }
    Ok(())
}
