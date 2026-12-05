use laravel::inertia::{self, Props, props};
use laravel::prelude::*;
use serde_json::json;

pub struct HandleInertiaRequests;

impl inertia::Middleware for HandleInertiaRequests {
    async fn share(&self, request: &Request) -> laravel::Result<Props> {
        // User hiện tại cho FE: `null` khi chưa đăng nhập.
        let user: Option<crate::models::User> = request.user().await?;
        Ok(props! {
            name => laravel::config().app.name.clone(),
            auth => json!({ "user": user.map(|u| crate::http::serialize::user_json(&u)) }),
            status => request.session().ok().and_then(|session| session.get::<String>("status")),
        })
    }

    fn error_page(&self) -> Option<&str> {
        Some("Error")
    }
}
