use laravel::http::header;
use laravel::http::{HeaderValue, Middleware, Next};
use laravel::prelude::*;

/// Ép `Accept: application/json` cho route API: thiếu Accept JSON thì
/// 401 của guard sẽ bị render thành redirect 302 về `/login` thay vì
/// JSON. Chỉ set khi `wants_json()` sai.
#[derive(Debug, Clone, Default)]
pub struct ForceJsonAccept;

impl Middleware for ForceJsonAccept {
    async fn handle(&self, mut request: Request, next: Next) -> laravel::Result<Response> {
        if !request.wants_json() {
            request
                .headers_mut()
                .insert(header::ACCEPT, HeaderValue::from_static("application/json"));
        }
        Ok(next.run(request).await)
    }
}
