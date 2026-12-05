use laravel::inertia::{self, Page, props};

/// GET /login — trang đăng nhập dashboard (chưa login mới vào được).
/// Đánh dấu `page(login)` để middleware `Authenticate` redirect guest
/// về đây thay vì trả 401 (D4) — như mẫu LaraNAS.
#[laravel::auth::page(login)]
pub async fn show_login() -> Page {
    inertia::render("Login", props! {})
}

/// GET / — Dashboard tổng quan usage.
#[laravel::auth::page(home)]
pub async fn dashboard() -> Page {
    inertia::render("Dashboard", props! {})
}

/// GET /providers — quản lý kết nối provider.
pub async fn providers() -> Page {
    inertia::render("Providers", props! {})
}

/// GET /combos — quản lý combo fallback.
pub async fn combos() -> Page {
    inertia::render("Combos", props! {})
}

/// GET /keys — quản lý API key /v1.
pub async fn keys() -> Page {
    inertia::render("Keys", props! {})
}

/// GET /usage — lịch sử + thống kê usage.
pub async fn usage() -> Page {
    inertia::render("Usage", props! {})
}

/// GET /settings — cài đặt + pricing.
pub async fn settings() -> Page {
    inertia::render("Settings", props! {})
}
