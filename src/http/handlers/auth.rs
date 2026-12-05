use laravel::auth::{Auth, Authenticated};
use laravel::config::Section;
use laravel::hash;
use laravel::model::create;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use serde_json::json;

use crate::config::JwtConfig;
use crate::http::{respond, validate};
use crate::models::User;
use crate::services::jwt;

/// POST /api/v1/auth/login — public. Sai credentials -> 401.
/// Đúng -> tạo session (cookie) + trả 200 cặp token JWT 2-token.
pub async fn login(auth: Auth<User>, jwt_config: Section<JwtConfig>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let email = validate::as_str(&body, "email").unwrap_or("");
    let password = validate::as_str(&body, "password").unwrap_or("");

    // F3: chỉ đếm lần đăng nhập SAI (5 lần/phút theo email + IP).
    // Đăng nhập đúng thì `clear` counter. Lỗi cache thì bỏ qua
    // (fail-open) để login không vỡ vì rate limiter.
    let limit = Limit::per_minute(5);
    let login_key = format!("login:{}|{}", email.to_lowercase(), request.ip());
    if rate_limit::check(&login_key, limit)
        .await
        .map(|r| r.is_err())
        .unwrap_or(false)
    {
        return Ok(respond::fail(429, "Đăng nhập sai quá nhiều lần, thử lại sau 1 phút."));
    }

    let Some(user) = User::query().filter(User::email.eq(email)).first().await? else {
        let _ = rate_limit::hit(&login_key, limit).await;
        return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
    };
    let pw = laravel::hash::Password::from(password);
    if !hash::check(&pw, &user.password).await {
        let _ = rate_limit::hit(&login_key, limit).await;
        return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
    }
    let _ = rate_limit::clear(&login_key).await;
    auth.login(&user).await?;

    let (access, refresh, sid) = match jwt::issue_pair(&jwt_config, &user) {
        Ok(pair) => pair,
        Err(_) => return Ok(respond::fail(500, "Không tạo được mã token.")),
    };
    if store_issued_refresh(&jwt_config, &user, &refresh, &sid).await.is_err() {
        return Ok(respond::fail(500, "Không tạo được mã token."));
    }
    Ok(jwt::respond_with_token_pair(&user, access, refresh, &jwt_config, 200))
}

/// POST /api/v1/auth/register — chỉ admin đang đăng nhập mới được tạo
/// user mới. Trả 201 + cặp token của user mới.
pub async fn register(
    Authenticated(admin): Authenticated<User>,
    jwt_config: Section<JwtConfig>,
    request: Request,
) -> respond::ApiResult {
    if !admin.is_admin {
        return Ok(respond::forbidden("Chỉ quản trị viên mới tạo được tài khoản."));
    }
    let body = validate::body(&request).await;
    let name = match validate::required_str(&body, "name") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let email = match validate::required_str(&body, "email") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    let password = match validate::required_str(&body, "password") {
        Ok(v) => v,
        Err(e) => return Ok(respond::bad_request(e)),
    };
    if password.len() < 8 {
        return Ok(respond::bad_request("Mật khẩu phải có ít nhất 8 ký tự."));
    }
    if User::query().filter(User::email.eq(email.clone())).count().await? > 0 {
        return Ok(respond::bad_request("Email đã được sử dụng."));
    }
    let is_admin = validate::as_bool(&body, "is_admin").unwrap_or(false);
    let user: User = create!(User {
        name: name,
        email: email,
        password: password.as_str(),
        is_admin: is_admin,
    })
    .await?;

    let (access, refresh, sid) = match jwt::issue_pair(&jwt_config, &user) {
        Ok(pair) => pair,
        Err(_) => return Ok(respond::fail(500, "Không tạo được mã token.")),
    };
    if store_issued_refresh(&jwt_config, &user, &refresh, &sid).await.is_err() {
        return Ok(respond::fail(500, "Không tạo được mã token."));
    }
    Ok(jwt::respond_with_token_pair(&user, access, refresh, &jwt_config, 201))
}

/// Lưu row refresh token vừa cấp. Decode lại refresh token vừa ký để lấy
/// `jti` + `exp`. Lỗi -> `Err` (500 ở caller): không trả cặp token khi
/// row chưa lưu.
async fn store_issued_refresh(config: &JwtConfig, user: &User, refresh: &str, sid: &str) -> laravel::Result<()> {
    let Some(claims) = jwt::decode_token(config, refresh, true) else {
        return Err(laravel::Error::msg("Không tạo được mã token."));
    };
    jwt::store_refresh_token(&jwt::sha256_hex(&claims.jti), user.id, sid, claims.exp).await
}

/// POST /api/v1/auth/refresh — ngoài nhóm guard, tự xác thực.
/// Thứ tự kiểm tra là contract (ke-hoach-2token §3.3):
/// 1. Thiếu token -> 401 credentials.
/// 2. Decode fail -> 401.
/// 3. `typ` != "refresh" -> 401.
/// 4. Hết `exp` -> 401 token hết hạn.
/// 5. Không có row theo `jti_hash` -> 401.
/// 6. `sub` không parse được user id -> 401 (không thu hồi family).
/// 7. Row `expires_at` đã qua -> 401 token hết hạn.
/// 8. Row đã thu hồi -> reuse detection: thu hồi cả family `sid` + 401.
/// 9. Xoay vòng: thu hồi row cũ, cấp cặp mới giữ nguyên mốc tuyệt đối,
///    lưu row mới.
/// 10. Trả cặp mới.
pub async fn refresh(jwt_config: Section<JwtConfig>, request: Request) -> respond::ApiResult {
    let body = validate::body(&request).await;
    let Some(token) = validate::as_str(&body, "refresh_token") else {
        return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
    };
    let Some(claims) = jwt::decode_token(&jwt_config, token, false) else {
        return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
    };
    if claims.typ != jwt::TOKEN_TYPE_REFRESH {
        return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
    }
    if claims.exp <= jwt::now_epoch() {
        return Ok(respond::fail(401, "Phiên đăng nhập đã hết hạn."));
    }
    let jti_hash = jwt::sha256_hex(&claims.jti);
    let Some(row) = jwt::find_refresh_token_by_jti_hash(&jti_hash).await? else {
        return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
    };
    let Some(user_id) = jwt::subject_user_id(&claims) else {
        return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
    };
    let now: laravel::time::Timestamp = laravel::now().into();
    if row.expires_at < now {
        return Ok(respond::fail(401, "Phiên đăng nhập đã hết hạn."));
    }
    if row.revoked_at.is_some() {
        // Tái sử dụng refresh token đã thu hồi: thu hồi cả family.
        let _ = jwt::revoke_refresh_family(&claims.sid, user_id).await;
        return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
    }
    let Some(user) = User::find(user_id).await? else {
        return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
    };
    let refresh_expires_at = row.expires_at.as_second() as u64;
    let (access, refresh_new) = match jwt::issue_rotated_pair(&jwt_config, &user, &claims.sid, refresh_expires_at) {
        Ok(pair) => pair,
        Err(_) => return Ok(respond::fail(500, "Không tạo được mã token.")),
    };
    if jwt::revoke_refresh_token(&jti_hash).await.is_err() {
        return Ok(respond::fail(500, "Không tạo được mã token."));
    }
    if store_issued_refresh(&jwt_config, &user, &refresh_new, &claims.sid)
        .await
        .is_err()
    {
        return Ok(respond::fail(500, "Không tạo được mã token."));
    }
    Ok(jwt::respond_with_token_pair(
        &user,
        access,
        refresh_new,
        &jwt_config,
        200,
    ))
}

/// POST /api/v1/auth/logout — ngoài nhóm guard, tự xác thực.
/// - Bearer access: blacklist `jti` + thu hồi refresh theo `sid`.
/// - Bearer refresh: thu hồi trực tiếp row đó (access còn sống tối đa
///   tới `exp` 1 ngày — xem ke-hoach-2token §9.4).
/// - Bearer sai -> 401, không xóa session. Guest -> 401.
/// - Logout bằng access token đã hết hạn vẫn 200.
pub async fn logout(auth: Auth<User>, jwt_config: Section<JwtConfig>, request: Request) -> respond::ApiResult {
    if let Some(token) = request.bearer_token() {
        let Some(claims) = jwt::decode_token(&jwt_config, token, false) else {
            return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
        };
        let Some(user_id) = jwt::subject_user_id(&claims) else {
            return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
        };
        match claims.typ.as_str() {
            jwt::TOKEN_TYPE_ACCESS => {
                let _ = jwt::blacklist_jti(&claims.jti, user_id, claims.exp).await;
                if claims.sid.is_empty() {
                    let _ = jwt::revoke_all_user_refresh_tokens(user_id).await;
                } else {
                    let _ = jwt::revoke_refresh_family(&claims.sid, user_id).await;
                }
            }
            jwt::TOKEN_TYPE_REFRESH => {
                let _ = jwt::revoke_refresh_token(&jwt::sha256_hex(&claims.jti)).await;
            }
            _ => return Ok(respond::fail(401, "Thông tin đăng nhập không đúng.")),
        }
    } else {
        let Some(user) = auth.user().await? else {
            return Ok(respond::fail(401, "Thông tin đăng nhập không đúng."));
        };
        let _ = user;
        auth.logout().await?;
        return Ok(respond::message_only("Đã đăng xuất."));
    }
    // Có Bearer: cũng xóa session nếu có, nhưng không lỗi khi không có.
    let _ = auth.logout().await;
    Ok(respond::message_only("Đã đăng xuất."))
}

/// GET /api/v1/auth/me — user hiện tại (guard JwtAuth).
pub async fn me(Authenticated(user): Authenticated<User>) -> respond::ApiResult {
    Ok(respond::ok(json!({ "user": crate::http::serialize::user_json(&user) })))
}
