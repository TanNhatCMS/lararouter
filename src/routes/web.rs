use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{pages, v1};
use crate::http::middleware::ForceJsonAccept;
use crate::routes::api;

pub fn routes(route: &mut Router) {
    // API quản lý trong nhóm `web` (có session) — xem ghi chú ở api.rs.
    // `ForceJsonAccept` gắn ở nhóm ngoài để chạy TRƯỚC guard: thiếu
    // `Accept` JSON thì 401 vẫn render JSON thay vì redirect 302.
    route.prefix("/api/v1").middleware(ForceJsonAccept).group(|route| {
        api::routes(route);
    });

    // Compatibility API `/v1/*` — xác thực trong handler
    // (JWT access token hoặc API key), không qua session guard.
    // F3: rate limit 600 req/phút theo client (IP, vì auth chạy
    // trong handler) — đủ rộng cho client bình thường, chặn 1 key
    // đốt hết quota. Health check không nằm trong nhóm này.
    route
        .prefix("/v1")
        .middleware(ForceJsonAccept)
        .middleware(Throttle::per_minute(600).bucket("v1"))
        .group(|route| {
            route.post("/chat/completions", v1::chat_completions);
            route.post("/messages", v1::messages);
            route.post("/responses", v1::responses);
            route.get("/models", v1::models);
            route.post("/messages/count_tokens", v1::count_tokens);
            route.post("/embeddings", v1::not_implemented);
            route.post("/audio/transcriptions", v1::not_implemented);
            route.post("/audio/speech", v1::not_implemented);
            route.post("/images/generations", v1::not_implemented);
            route.post("/videos", v1::not_implemented);
            route.post("/search", v1::not_implemented);
        });

    // Trang Inertia (cần đăng nhập session, trừ /login).
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/login", pages::show_login);
    });
    route.get("/", pages::dashboard).middleware(Authenticate);
    route.get("/providers", pages::providers).middleware(Authenticate);
    route.get("/combos", pages::combos).middleware(Authenticate);
    route.get("/keys", pages::keys).middleware(Authenticate);
    route.get("/usage", pages::usage).middleware(Authenticate);
    route.get("/settings", pages::settings).middleware(Authenticate);

    route.fallback(async |request: Request| {
        if request.path().starts_with("/api/") || request.path().starts_with("/v1/") {
            Err(laravel::abort(404))
        } else {
            Ok(laravel::http::Redirect::to("/").into_response())
        }
    });
}
