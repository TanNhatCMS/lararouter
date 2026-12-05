use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::PreventRequestForgery;
use laravel::{Application, inertia, model};

use crate::http::guards::AuthFailure;
use crate::http::middleware::{BearerSkipsForgery, HandleInertiaRequests};
use crate::http::respond;
use crate::models::User;
use crate::routes;

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(laravel::db::migrations!("database/migrations"))
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_routing(|routing, _| {
            // API đăng ký trong nhóm web (có session) — xem routes/web.rs.
            routing
                .web(routes::web::routes)
                .channels(routes::channels::routes)
                .health("/health");
        })
        .with_middleware(|middleware, _| {
            // CSRF: thay `PreventRequestForgery` bằng wrapper
            // `BearerSkipsForgery` (miễn CSRF khi có Bearer, giữ nguyên
            // khi không có). `middleware.replace(...)` không dùng được ở
            // đây: nó chỉ đổi middleware CÙNG type — phải gỡ hẳn rồi
            // append wrapper vào cuối nhóm `web`.
            middleware.remove::<PreventRequestForgery>();
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
                web.append(BearerSkipsForgery::new());
            });
        })
        .with_errors(|errors, _| {
            // 401 của guard (`AuthFailure`) trên `/api/v1/*` và `/v1/*`
            // -> envelope `{success:false, message:...}` thay vì body
            // mặc định của framework.
            errors.render(|error: &AuthFailure, request, status| {
                if !(request.path().starts_with("/api/v1/") || request.path().starts_with("/v1/")) {
                    return None;
                }
                Some(respond::fail(status.as_u16(), error.message()))
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
