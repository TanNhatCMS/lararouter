use laravel::db::AnyTransaction;

/// 11 bảng gốc của 9router (`src/lib/db/schema.js`, SCHEMA_VERSION=2),
/// giữ nguyên tên bảng/cột (camelCase) để tương thích hình thức với DB gốc.
/// `data` các bảng chứa secret được mã hóa ở tầng service, không phải ở
/// đây — migration chỉ định nghĩa cột TEXT.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("_meta", |table| {
            table.string("key").primary();
            table.text("value");
        })
        .await?;

    tx.schema()
        .create("settings", |table| {
            table.big_integer("id").primary();
            table.text("data");
        })
        .await?;

    tx.schema()
        .create("providerConnections", |table| {
            table.string("id").primary();
            table.string("provider").index();
            table.string("authType");
            table.string("name").nullable();
            table.string("email").nullable();
            table.big_integer("priority").default(0).index();
            table.boolean("isActive").default(true).index();
            table.text("data");
            table.timestamp("lastUsedAt").nullable();
            table.big_integer("consecutiveUseCount").default(0);
            table.timestamp("createdAt");
            table.timestamp("updatedAt");
        })
        .await?;

    tx.schema()
        .create("providerNodes", |table| {
            table.string("id").primary();
            table.string("type").nullable().index();
            table.string("name").nullable();
            table.text("data");
            table.timestamp("createdAt");
            table.timestamp("updatedAt");
        })
        .await?;

    tx.schema()
        .create("proxyPools", |table| {
            table.string("id").primary();
            table.boolean("isActive").default(true).index();
            table.string("testStatus").nullable().index();
            table.text("data");
            table.timestamp("createdAt");
            table.timestamp("updatedAt");
        })
        .await?;

    tx.schema()
        .create("apiKeys", |table| {
            table.string("id").primary();
            table.string("key").unique().index();
            table.string("name").nullable();
            table.string("machineId").nullable();
            table.boolean("isActive").default(true);
            table.boolean("accessRestricted").default(false);
            table.text("accessAllow").nullable();
            table.timestamp("createdAt");
        })
        .await?;

    tx.schema()
        .create("combos", |table| {
            table.string("id").primary();
            table.string("name").unique().index();
            table.string("kind").nullable();
            table.text("models");
            table.timestamp("createdAt");
            table.timestamp("updatedAt");
        })
        .await?;

    tx.schema()
        .create("kv", |table| {
            table.id();
            table.string("scope").index();
            table.string("key");
            table.text("value");
            table.timestamps();
        })
        .await?;

    // Seed: schema version + settings rỗng (id=1).
    tx.query("INSERT OR IGNORE INTO _meta (key, value) VALUES ('schemaVersion', '2')")
        .statement()
        .await?;
    tx.query("INSERT OR IGNORE INTO settings (id, data) VALUES (1, '{}')")
        .statement()
        .await?;

    Ok(())
}
