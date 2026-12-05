use laravel::testing::prelude::*;

#[laravel::test]
async fn health_endpoint_is_ok(app: Application) {
    app.get("/health").await.assert_ok();
}

#[laravel::test]
async fn v1_models_requires_auth(app: Application) {
    app.get("/v1/models").await.assert_status(401);
}

#[laravel::test]
async fn v1_chat_completions_requires_auth(app: Application) {
    app.post("/v1/chat/completions")
        .json(json!({ "model": "claude/claude-sonnet-5", "messages": [] }))
        .await
        .assert_status(401);
}

#[laravel::test]
async fn api_v1_requires_auth(app: Application) {
    app.get("/api/v1/providers").await.assert_status(401);
}

#[laravel::test]
async fn login_with_wrong_credentials_is_unauthorized(app: Application) {
    app.post("/api/v1/auth/login")
        .json(json!({ "email": "nobody@example.com", "password": "wrong-password" }))
        .await
        .assert_status(401);
}
