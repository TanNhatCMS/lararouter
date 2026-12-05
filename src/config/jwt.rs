use laravel::config::Section;
use laravel::time::ExactDuration;

/// JWT (HS256) 2-token — port theo mẫu LaraNAS (`src/config/jwt.rs`).
/// - `JWT_SECRET`: BẮT BUỘC, >= 32 byte. Thiếu/blank -> app không boot.
/// - `JWT_TTL` (phút, mặc định 1440 = 1 ngày): access TTL.
/// - `JWT_REFRESH_TTL` (phút, mặc định 20160 = 14 ngày): mốc tuyệt đối
///   của refresh token tính từ lúc login (không trượt khi xoay vòng).
/// - `iss` cố định `"lararouter"` (const trong `services::jwt`).
#[derive(Debug, Clone, Section)]
pub struct JwtConfig {
    #[env("JWT_SECRET", required)]
    pub secret: String,

    #[env("JWT_TTL", minutes, default = 1440)]
    pub ttl: ExactDuration,

    #[env("JWT_REFRESH_TTL", minutes, default = 20160)]
    pub refresh_ttl: ExactDuration,
}
