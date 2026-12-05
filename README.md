# LaraRouter

Proxy/router tương thích OpenAI, chạy local: kết nối Claude Code, Codex, Cursor,
Antigravity, Kiro và nhiều client khác tới nhiều provider qua một endpoint duy nhất
`http://localhost:20128/v1`.

Viết bằng **Laravel Rust 0.1.5** (Axum + Tokio), dashboard **Inertia React**,
database **SQLite** local-first (WAL). Một binary duy nhất, không cần Node chạy nền.

## Tính năng (MVP)

- Endpoint tương thích OpenAI: `/v1/chat/completions`, `/v1/messages` (Claude),
  `/v1/responses` (Codex), `/v1/models`, `/v1/messages/count_tokens` — kèm SSE streaming.
  `/v1/responses` stream trả event Responses thật (`response.output_text.delta` /
  `response.completed`): Codex native passthrough, provider khác dịch từ OpenAI chunk.
- Dịch định dạng OpenAI ↔ Claude ↔ Gemini ↔ Kiro (kèm tool calling, reasoning).
- RTK Token Saver: nén diff/grep/log trước khi gửi upstream (tiết kiệm token).
- Fallback 3 tầng: thử lần lượt các model trong combo khi gặp 429/5xx/timeout.
- Multi-account: nhiều connection cùng provider, round-robin theo priority.
- Quota tracking: usage theo ngày/provider, dashboard thống kê.
- Auth: JWT 2-token (access 1 ngày + refresh 14 ngày, xoay vòng + reuse detection);
  `/v1` chấp nhận JWT access token hoặc API key (`lr_…`).
- Token/credential của provider mã hóa at-rest (AES-256).

## Provider MVP

Claude, Codex, Antigravity, Kiro, GLM, MiniMax, DeepSeek, Groq + node
OpenAI-compatible tùy chỉnh + Ollama (local).

> Trạng thái kiểm chứng: các provider chưa test live được ghi `UNVERIFIED — chưa kiểm chứng live`
> trong `.bangiao/thay-doi.md`. Chưa dùng key thật để test.

## Endpoint quản lý (bổ sung sau Reviewer)

- `/api/v1/models/*`: alias, custom model, disabled, availability, test.
  `/v1/models` trả cả custom model + alias, trừ model bị disabled.
- `/api/v1/cli-tools`: config Claude Code (`~/.claude/settings.json`) và
  Codex (`~/.codex/config.toml`) — chỉ trả nội dung config, KHÔNG tự ghi
  file của user (tự merge vào file hiện có).
- `/api/v1/providers/validate`, `/providers/test-batch`,
  `/providers/suggested-models`; `/api/v1/combos/presets`;
  `/api/v1/usage/providers`; `/api/v1/settings/require-login`.
- Rate limiting: login sai 5 lần/phút/email+IP; `/v1` 600 req/phút/client.

## Giới hạn đã biết

- `POST /v1/messages` stream trả 501 (chỉ non-stream trong MVP) — dùng
  `/v1/chat/completions` stream hoặc `stream=false`.
- Nút Test connection chỉ hỗ trợ thật cho Claude, GLM, MiniMax, DeepSeek,
  Groq, Ollama; Codex/Antigravity/Kiro/generic trả `ok: false` với message
  "chưa hỗ trợ test" (xem `.bangiao/thay-doi.md` F12).
- Kiro: parser event-stream không verify CRC, event lạ ngoài
  `assistantResponseEvent`/`messageStopEvent` bị bỏ qua (F14).
- Antigravity gửi key qua header `x-goog-api-key` (không còn trong URL).
  Chưa test live — xem `.bangiao/thay-doi.md`.

## Chạy

```bash
cp .env.example .env
cargo run -- key:generate        # tạo APP_KEY
# Đặt JWT_SECRET (>= 32 ký tự) và SEED_ADMIN_PASSWORD trong .env
cargo run -- migrate             # tạo schema SQLite
SEED_ADMIN_PASSWORD=... cargo run -- lararouter:seed-admin
cargo run -- serve               # http://127.0.0.1:20128
```

Dashboard: `http://localhost:20128/login` (tài khoản admin đã seed).

Client: đặt `ANTHROPIC_BASE_URL=http://localhost:20128/v1` (hoặc
`OPENAI_BASE_URL=...`) + API key tạo ở trang Keys.

## Cấu hình

Xem `.env.example`. Biến quan trọng:

- `DATABASE_URL` — SQLite WAL (mặc định `./storage/data.sqlite`)
- `JWT_SECRET` — bắt buộc, ≥32 ký tự
- `JWT_TTL=1440` (phút), `JWT_REFRESH_TTL=20160` (phút)
- `SERVER_HOST=127.0.0.1`, `SERVER_PORT=20128` (framework đọc 2 biến này, KHÔNG phải `PORT`/`HOSTNAME`)

## Phát triển

```bash
source ~/workspace/devtools/env.sh
cargo fmt && cargo clippy --all-targets
cargo test
bun run types:check && bun run build
```

Chi tiết kiến trúc: `.bangiao/ke-hoach.md`. Bàn giao Coder: `.bangiao/thay-doi.md`.
