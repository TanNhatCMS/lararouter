use laravel::auth::Authenticate;
use laravel::prelude::*;

use crate::http::guards::JwtAuth;
use crate::http::handlers::{auth, cli_tools, combos, keys, models, oauth, providers, settings, usage};
use crate::http::middleware::BearerSkipsForgery;

/// API quản lý `/api/v1/*` — đăng ký trong nhóm `web` (có session), xem
/// `src/routes/web.rs`. Nhóm `api` của framework là stateless nên
/// session guard không chạy trên đó (bài học LaraNAS).
///
/// Bảo vệ: nhóm protected dùng `Authenticate::via::<JwtAuth>()` (dual
/// auth session OR Bearer access token). Riêng login/refresh/logout nằm
/// NGOÀI nhóm guard (guard validate `exp` nên token hết hạn sẽ bị chặn
/// 401 trước khi handler kịp chạy).
pub fn routes(route: &mut Router) {
    // Login public — rate limit 5 lần SAI/phút theo email+IP (F3,
    // chỉ đếm lần sai, đăng nhập đúng thì `clear`, lỗi cache fail-open).
    route
        .post("/auth/login", auth::login)
        .without_middleware::<BearerSkipsForgery>();
    // Refresh public-guard — ngoài nhóm guard.
    route
        .post("/auth/refresh", auth::refresh)
        .without_middleware::<BearerSkipsForgery>();
    // Logout tự xác thực trong handler — ngoài nhóm guard (F1 LaraNAS:
    // logout bằng access token đã hết hạn vẫn 200).
    // KHÔNG miễn CSRF: session logout vẫn cần XSRF; có Bearer thì
    // wrapper BearerSkipsForgery cho qua.
    route.post("/auth/logout", auth::logout);

    route.middleware(Authenticate::via::<JwtAuth>()).group(|route| {
        route.post("/auth/register", auth::register);
        route.get("/auth/me", auth::me);
        // N3: `status` là alias của `me` (§5.2 ghi login/logout/status
        // là MVP; thông tin trả về như nhau — user hiện tại).
        route.get("/auth/status", auth::me);

        // Providers + nodes
        route.get("/providers", providers::index);
        route.post("/providers", providers::store);
        route.post("/providers/validate", providers::validate);
        route.post("/providers/test-batch", providers::test_batch);
        route.get("/providers/suggested-models", providers::suggested_models);
        route.delete("/providers/{id}", providers::destroy);
        route.post("/providers/{id}/test", providers::test);
        route.get("/provider-nodes", providers::nodes_index);
        route.post("/provider-nodes", providers::nodes_store);

        // Models: alias / custom / disabled / availability / test (F3)
        route.get("/models/aliases", models::aliases);
        route.put("/models/aliases", models::aliases_upsert);
        route.delete("/models/aliases/{key}", models::aliases_delete);
        route.get("/models/custom", models::custom);
        route.post("/models/custom", models::custom_store);
        route.delete("/models/custom/{key}", models::custom_delete);
        route.get("/models/disabled", models::disabled);
        route.put("/models/disabled", models::disabled_update);
        route.get("/models/availability", models::availability);
        route.post("/models/test", models::test);

        // CLI tools config: Claude Code + Codex (F3, chỉ trả config,
        // không tự ghi file của user)
        route.get("/cli-tools", cli_tools::index);
        route.get("/cli-tools/{tool}", cli_tools::show);

        // OAuth
        route.get("/oauth/{provider}/authorize", oauth::authorize);
        route.post("/oauth/{provider}/exchange", oauth::exchange);
        route.post("/oauth/kiro/import", oauth::kiro_import);
        route.post("/oauth/{provider}/refresh/{id}", oauth::refresh_connection);

        // Combos (+ presets, F3)
        route.get("/combos", combos::index);
        route.post("/combos", combos::store);
        route.get("/combos/presets", combos::presets);
        route.post("/combos/presets/{preset}", combos::presets_apply);
        route.put("/combos/{id}", combos::update);
        route.delete("/combos/{id}", combos::destroy);

        // API keys
        route.get("/keys", keys::index);
        route.post("/keys", keys::store);
        route.post("/keys/{id}/revoke", keys::revoke);
        route.delete("/keys/{id}", keys::destroy);

        // Usage
        route.get("/usage/history", usage::history);
        route.get("/usage/stats", usage::stats);
        route.get("/usage/chart", usage::chart);
        route.get("/usage/logs", usage::logs);
        route.get("/usage/providers", usage::providers);

        // Settings + pricing (+ require-login, F3)
        route.get("/settings", settings::show);
        route.put("/settings", settings::update);
        route.get("/settings/require-login", settings::require_login);
        route.put("/settings/require-login", settings::require_login_update);
        route.get("/pricing", settings::pricing);
        route.put("/pricing", settings::pricing_update);
    });
}
