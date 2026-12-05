use laravel::config::database::Database;
use laravel::config::{self, Env};

/// SQLite local-first: `DB_CONNECTION=sqlite`,
/// `DATABASE_URL=sqlite://./storage/data.sqlite?mode=rwc&journal_mode=WAL&synchronous=NORMAL&busy_timeout=5000`
/// (xem `.env.example`). Không thêm connection khác trong MVP.
#[config::section]
fn database(env: &Env) -> Database {
    Database::from_env(env)
}
