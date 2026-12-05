use laravel::http::middleware::PreventRequestForgery;
use laravel::http::{Middleware, Next};
use laravel::prelude::*;

/// Miễn CSRF có điều kiện cho Bearer: request có `Authorization: Bearer`
/// -> cho qua thẳng; không có -> gọi `PreventRequestForgery` như cũ.
/// Bearer không phải credential ambient (trình duyệt không tự gắn
/// `Authorization` cross-origin) nên CSRF không áp dụng cho nó.
#[derive(Debug, Clone, Default)]
pub struct BearerSkipsForgery {
    forgery: PreventRequestForgery,
}

impl BearerSkipsForgery {
    #[must_use]
    pub fn new() -> Self {
        Self {
            forgery: PreventRequestForgery::new(),
        }
    }
}

impl Middleware for BearerSkipsForgery {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if request.bearer_token().is_some() {
            return Ok(next.run(request).await);
        }
        self.forgery.handle(request, next).await
    }
}
