# LaraRouter — AGENTS.md

LaraRouter: proxy/router tương thích OpenAI, port 9router sang Laravel Rust
(Laravel Rust 0.1.5, Axum + Tokio, Inertia React, SQLite local-first).
Repo dự kiến: `TanNhatCMS/lararouter` (chưa tạo — việc của user).
Kế hoạch gốc: `.bangiao/ke-hoach.md` (423 dòng); bàn giao Coder:
`.bangiao/thay-doi.md`. Nguồn tham chiếu: `/tmp/lararouter-src/`
(`9router`, `9router-extended`, `9routerx`) — KHÔNG commit vào repo.

## Layout

- `src/app.rs` — cấu hình app, migrations, auth session, routing web, middleware, error render.
- `src/routes/web.rs` — `/api/v1` (nhóm web, có session) + `/v1` (compat API) + trang Inertia.
- `src/routes/api.rs` — API quản lý `/api/v1/*` (đăng ký trong nhóm `web`, xem ghi chú trong file).
- `src/http/handlers/` — `auth`, `v1`, `providers`, `combos`, `keys`, `usage`, `settings`, `oauth`, `pages`,
  `models` (alias/custom/disabled/availability/test), `cli_tools` (config Claude Code + Codex, chỉ trả nội dung).
- `src/http/guards.rs` — `JwtAuth` (dual session OR Bearer) + `authenticate_v1` (JWT access OR API key SHA-256).
- `src/http/middleware/` — `BearerSkipsForgery`, `ForceJsonAccept`, `HandleInertiaRequests`.
- `src/services/` — `jwt`, `credentials` (mã hóa at-rest), `providers` (registry 9 provider MVP),
  `translator` (OpenAI↔Claude↔Gemini↔Kiro↔Responses), `rtk` (token saver, chạy 1 lần trước vòng fallback),
  `executors` (gọi upstream + SSE + Kiro SigV4/event-stream), `router` (resolve target + fallback + usage),
  `oauth` (PKCE từng provider).
- `src/models/` — 13 model (users, refresh_tokens, jwt_blacklist, providerConnections,
  providerNodes, apiKeys, combos, kv, proxyPools, usageHistory, usageDaily, requestDetails, settings).
- `database/migrations/` — 3 file: users + core router + usage/auth.
- `resources/js/pages/` — Login, Dashboard, Providers, Combos, Keys, Usage, Settings.
- `tests/` — `api.rs` (health + 401), `translator.rs`, `rtk.rs` (unit, không cần DB).

## Commands

- `source ~/workspace/devtools/env.sh` (exec shell chạy --norc, PATH không có cargo/bun).
- `cargo test` · `cargo fmt` · `cargo clippy --all-targets` (0 warning)
- `bun run types:check` · `bun run build` (frontend dùng `vp` scripts trong package.json)
- Boot: `cargo run -- serve` (PORT 20128, bind 127.0.0.1) → `GET /health` 200
- Seed admin: `SEED_ADMIN_PASSWORD=... cargo run -- lararouter:seed-admin`
- `cargo run -- key:generate` (tạo APP_KEY cho .env local)

## Quy tắc LaraRouter (bắt buộc)

- Port **20128**, SQLite WAL, file `$DATA_DIR/db/data.sqlite` (mặc định `./storage/data.sqlite`).
- Auth JWT 2-token (LaraNAS): access 1 ngày (1440 phút), refresh 14 ngày (20160 phút, mốc tuyệt đối),
  refresh lưu SHA-256 của jti, xoay vòng + reuse detection thu hồi cả family `sid`,
  logout bằng access đã hết hạn vẫn 200. `JWT_SECRET` bắt buộc ≥32 ký tự.
- `/v1` chấp nhận JWT access token HOẶC API key (`Authorization: Bearer lr_…` / `X-API-Key`);
  API key chỉ lưu SHA-256, key đầy đủ chỉ trả 1 lần lúc tạo.
- Token/credential của provider mã hóa at-rest bằng `laravel::crypt` (AES-256),
  KHÔNG lưu plaintext như upstream. Không secret thật trong code/test/log/docs; `.env` thật gitignored.
- Thứ tự xử lý: RTK nén TRƯỚC, dịch định dạng SAU. Fallback chỉ khi lỗi retryable (429/5xx/timeout).
- Provider nào chưa test live ghi `UNVERIFIED — chưa kiểm chứng live`. Không dùng key/token thật của user để test.
- Không copy code nguồn JS/Go vào repo; viết lại bằng Rust. Registry provider là dữ liệu, được phép chuyển.
- Route param dùng `{name}` + `Params<T>` extractor — KHÔNG dùng `:id`, KHÔNG nhận `String` trực tiếp.
- API quản lý đăng ký trong nhóm `web` (có session), KHÔNG dùng nhóm `api` stateless của framework.
- Migration forward-only; `db::table().insert` KHÔNG tự set timestamps — truyền tay.
- `Valid<T>` trả 422 theo framework — API quản lý validate tay, trả `{success:false, message}` + 400.
- Không `#[policy]` (sync, không query DB được). CSRF: `BearerSkipsForgery` thay `PreventRequestForgery`;
  `ForceJsonAccept` trên `/api/v1` + `/v1` để 401 render JSON thay vì redirect 302.
- Identity commit: `KietNT <113796420+TanNhatCMS@users.noreply.github.com>` — tuyệt đối không identity Jarvis.
  Không commit/push/mở PR — việc của user.

## Skills

Load skill tương ứng trong `.agents/skills/` (kế thừa từ demo scaffold):

- `writing-laravel-rust-apps` — docs framework theo đúng version đã cài.
- `database-and-models` — models, migrations forward-only, schema builder.
- `validation-and-input` — `Valid<T>`, `Query<T>`, validation tay cho API.
- `auth-and-authorization` — session/JWT auth, guards.
- `queues-and-workflows` — jobs, events, listeners, schedule.
- `testing-laravel-rust-apps` — `#[laravel::test]`, fakes, refresh database.
- `inertia-frontend` — Inertia v3 + React + TS pages, Vite Plus.
