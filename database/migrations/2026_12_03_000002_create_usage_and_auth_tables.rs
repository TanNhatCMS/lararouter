use laravel::db::AnyTransaction;

/// Usage ledger + diagnostics + JWT 2-token (refresh_tokens, jwt_blacklist).
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("usageHistory", |table| {
            table.id();
            table.timestamp("timestamp").index();
            table.string("provider").nullable().index();
            table.string("model").nullable().index();
            table.string("connectionId").nullable().index();
            table.string("apiKey").nullable();
            table.string("endpoint").nullable();
            table.big_integer("promptTokens").default(0);
            table.big_integer("completionTokens").default(0);
            table.double("cost").default(0.0);
            table.string("status").nullable();
            table.text("tokens").nullable();
            table.text("meta").nullable();
        })
        .await?;

    tx.schema()
        .create("usageDaily", |table| {
            table.id();
            table.string("dateKey").unique();
            table.text("data");
        })
        .await?;

    tx.schema()
        .create("requestDetails", |table| {
            table.string("id").primary();
            table.timestamp("timestamp").index();
            table.string("provider").nullable().index();
            table.string("model").nullable().index();
            table.string("connectionId").nullable().index();
            table.string("status").nullable();
            table.text("data");
        })
        .await?;

    tx.schema()
        .create("refresh_tokens", |table| {
            table.id();
            table.big_integer("user_id").index();
            table.string("jti_hash").unique();
            table.string("sid").index();
            table.timestamp("expires_at");
            table.timestamp("revoked_at").nullable();
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("jwt_blacklist", |table| {
            table.id();
            table.string("jti").unique();
            table.big_integer("user_id");
            table.timestamp("expires_at");
            table.timestamps();
        })
        .await?;

    Ok(())
}
