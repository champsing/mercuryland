# AGENTS.md

This file guides Claude Code or other AI coding agents when working in this repository.

## Project

**水星樂園 (Mercury Land)** — the official fan-community site for Malaysian streamer 惡靈 Oreki. It combines a VOD archive, a live-stream "penalty" tracker, a virtual economy (水星幣 / Mercury Coin) earned from YouTube live-chat, a Discord bot, a lucky-wheel, and a leaderboard. One Rust binary runs three concurrent tasks; a Vue 3 SPA is the frontend. A second small binary (`anonymous_guardian`) runs the anonymous guardian bot on Oreki's host.

- Frontend: Vue 3 (`<script setup>` SFC) + TypeScript, Vite 7, vue-router 4, Vuestic UI 1.10 (dark theme), Tailwind CSS 3 + SCSS, axios, vue-echarts/echarts, @vicons.
- Backend: Rust (edition 2024), actix-web 4, rusqlite 0.32 (bundled SQLite) + r2d2 + sea-query, poise/serenity (Discord), google-youtube3 (YouTube Data API v3), JWT (HMAC-SHA256), age (X25519).
- Database: single SQLite file `data/sqlite.db`, WAL mode, migrations via `PRAGMA user_version` (currently v15). `PRAGMA foreign_keys=ON` is enabled per connection, though no FK constraints are declared yet. The guardian keeps its own `data/guardian.db` on Oreki's host.
- License: Apache 2.0.

## Commands

### Backend (Rust)

```sh
cargo dev                # dev server with .env loaded (requires cargo-dotenv)
cargo run                # dev server on 0.0.0.0:8080 (env vars must already be set)
cargo build --release    # -> target/release/mercury_land
cargo run --bin anonymous_guardian -- keygen  # -> data/guardian.key (guardian host)
cargo run --bin anonymous_guardian            # guardian bot (needs data/guardian.json)
cargo fmt                # format
cargo test               # unit tests (#[cfg(test)] inline modules)
```

### Frontend (Node)

```sh
npm install
npm run dev              # Vite dev server on :5173
npm run build            # -> dist/
npm run preview
npm run format           # Prettier (tabWidth 4)
npm run format:check
npm test                 # vitest run
npm run test:watch
```

Run backend and frontend in two terminals during local dev; the frontend auto-targets `http://127.0.0.1:8080` in dev (see `web/composables/utils.ts`).

## Architecture

The main service is a single tokio binary (`src/main.rs`) running three restarted tasks plus a detached daily audit-prune task; on error each restarted task logs and retries after 60s; Ctrl+C triggers graceful shutdown. A separate `anonymous_guardian` binary (`src/guardian/`) runs the anonymous guardian bot on Oreki's host. The three tasks:

1. **`webpage::run`** — actix-web API on :8080, 26 routes under `/api`, CORS allowlist `localhost:5173` + `mercuryland.pp.ua`.
2. **`discord::run`** — poise/serenity bot, slash commands (all Traditional Chinese).
3. **`youtube::run`** — YouTube live-chat listener, polls every 60s, awards Mercury Coin.

Source layout:

- `src/webpage/` — API modules (`auth`, `wheel`, `video`, `penalty`, `leaderboard`, `setting`, `image`); routes registered in `mod.rs`. There is no anonymous web API.
- `src/anonymous.rs` — A-side anonymous flow: per-process HMAC author hash, per-message age encryption of the author UID to the guardian's X25519 public key, the JSON envelope, and the pending/sending/sent retry state.
- `src/guardian/` — B-side guardian bot (envelope receipt, `data/guardian.db`, record-channel log, independent 💀 reveal, `keygen`); `src/bin/anonymous_guardian.rs` is its entry point.
- `src/database/` — SQLite access layer (`user`, `video`, `penalty`, `image`, `config`, `anonymous`) + `migration/` (15 sequential SQL files; `014_anonymous_escrow.sql` drops the legacy `anonymous` table, `015_anonymous_guardian.sql` drops `anonymous_session` and adds the guardian ciphertext/status columns).
- `src/coin/` — Mercury Coin rules and chat-command handling.
- `src/discord/`, `src/youtube/` — bot and live-chat listener; `src/discord/anonymous.rs` owns the button/modal submission flow, the public post, and envelope delivery (A does not handle reactions).
- `src/config.rs`, `src/error.rs`, `src/lib.rs` — config, error type, module root.
- `src/audit.rs` — thread-safe JSONL audit writer; one daily file per category under `AUDIT_LOG_DIR` (default `logs`). Per-category retention is enforced in-process by `prune_loop` (at startup and every 24h): `auth` 3 months, `anonymous`/`coin`/`wheel` 6 months, all others forever; both `.log` and `.log.gz` are pruned and read. The read-only viewer API (`GET /api/audit/list`) is admin-only, takes an inclusive `from`/`to` range (max 366 days; legacy `date` still accepted), and reads `AUDIT_LOG_DIR`.
- `web/` — SPA: `router.ts` (11 page routes, a `/setting` → `/settings` backward-compatible redirect, and a catch-all 404 page; `/settings/audit` is an admin-only audit viewer reached from the settings page and not in the main nav), `components/` (per-feature folders), `composables/`, `assets/data/` (static JSON).

## Conventions

- **UI text, Discord commands/responses, and (historically) docs are Traditional Chinese.** Match that language when writing user-facing strings.
- **Version sync is mandatory**: `Cargo.toml` and `package.json` must carry the same version; CI (`check.yml`) fails otherwise. Bump both together.
- Formatting: `cargo fmt` (Rust), Prettier with `tabWidth: 4` (Vue/TS/CSS). No prettier/lint config beyond that.
- Vue components use `<script setup>` + TypeScript; composables live in `web/composables/` as `*.ts` with a colocated `*.test.ts`.
- Frontend path aliases (defined in both `vite.config.ts` and `vitest.config.ts`): `@` → `./web`, `@assets` → `./web/assets`, `@styles` → `./styles`, `@components` → `./web/components`, `@composables` → `./web/composables`. Keep both configs in sync.
- Rust modules are declared in `src/lib.rs`; binary entry is `src/main.rs`.
- **Audit logging**: instrument at the domain call site (web handler, Discord command, coin/YouTube path), never in `src/database/*`, so each event is recorded once. Web writes use `webpage::with_transaction_value_audited`; its closure returns `(value, Vec<AuditRecord>)` and the records are emitted only after the commit succeeds. Discord/coin/YouTube code calls `audit::record(...)` immediately after `transaction.commit()` and before any long `.await`. Records append to daily `{category}-YYYY-MM-DD.log` files under `AUDIT_LOG_DIR` (default `logs`, relative to the working directory); retention is enforced in-process per category (`auth` 3 months, `anonymous`/`coin`/`wheel` 6 months, others forever). The host backup script must not delete audit files (it may still gzip them), because it would override this policy. Audit failures are logged and swallowed — never let auditing fail a business operation.
- **Frontend HTTP**: all requests to the Mercury Land API go through the shared axios instance in `web/composables/axios.ts` (it injects the Bearer token and rejects URLs outside `/api/`). Raw `fetch` is only for third-party/external services, so the JWT is never sent to another origin.

## Testing

- **Frontend**: Vitest, `environment: "jsdom"`, setup file `web/test/setup.ts` mocks `vuestic-ui`'s `useToast` (keeps composable tests out of Vue's plugin context). Tests included via `web/**/*.test.ts`, colocated with the code under test.
- **Backend**: inline `#[cfg(test)]` unit tests in the modules themselves.
- New logic should include tests; `npm test` and `cargo test` are the gate (plus `vue-tsc --noEmit` for type-checking, run as part of CI).

## Gotchas

- **JWT secret is randomly generated on every boot** — server restart invalidates all sessions; admins re-login. This is intentional (no permanent admin session).
- **Web JWTs carry the Discord user ID** (`discord_id` claim), so admin identity comes from the token rather than a second lookup. `POST /api/auth/logout` revokes the token in memory until its expiry; the revocation map is cleared on restart along with every session.
- **Admin auth** is a static allowlist: decode JWT → Discord user ID → compare against `discord.admin` in `data/config.json`. No OAuth.
- **All SQLite access goes through `webpage::with_transaction_value` (or `webpage::run_blocking`)** so the synchronous `rusqlite` work runs on the blocking pool instead of an actix worker thread. The closure must return `Send + 'static` data; build the `HttpResponse` afterwards.
- **No foreign-key constraints** — all cross-table relations are implicit/logical. Enforcement (`PRAGMA foreign_keys=ON`) is on, so add FKs deliberately and migrate existing data first.
- **Anonymous messages use a two-bot guardian, not a shutdown dump** — A (`src/anonymous.rs`, this host) sees the UID at submission, hashes it with a per-process HMAC key (changes on restart), encrypts `{schema, anonymous_id, uid, handle, display_name}` to B's age X25519 public key (`discord.anonymous_guardian_pubkey` in `data/config.json`), and stores the ciphertext in `anonymous_message` in the same transaction. A posts the public `匿名水星 #{id}` embed, then a JSON envelope (anonymous/public message ids, guild/channel ids, content, image URL, author hash, base64 ciphertext, timestamp) to the private envelope channel (`channel_anonymous_envelope`, config id 5). Envelope delivery is claim-based (`guardian_status` pending/sending/sent) with a 60s retry loop; `sending` rows reset to pending at startup. B (`src/guardian/`, Oreki's host) stores the ciphertext in its own `data/guardian.db`, posts the record log to the private record channel, and reacts ✅; it scans the envelope channel on startup (only the most recent page when its DB is empty, otherwise resumes after the last envelope message id). B independently observes 💀 reactions, requires the reactor to be `revealer`, decrypts only that message, and replies with the red reveal embed to the record channel. A is not in the record channel and never receives plaintext; B exposes no decrypt API to A. There is no graceful-shutdown author map and no SIGKILL key-loss window. Limits: A necessarily sees the UID (a modified A or host root can log it before encrypting); a leaked A bot token can hijack the gateway for future submissions; a malicious A can substitute B's public key or encrypt a wrong UID (framing); Oreki holds B's private key and can bulk-decrypt; `data/guardian.key` and `data/guardian.db` are the new crown jewels; traffic analysis is out of scope. Audit (category `anonymous`, 6 months): A writes `anonymous.message.create`/`anonymous.envelope.sent`/`anonymous.envelope.failed`, B writes `anonymous.envelope.received`/`anonymous.message.reveal` (only the reveal log on Oreki's host includes UID/handle/display name).
- **Migrations** are applied by comparing `PRAGMA user_version`; add a new sequential file under `src/database/migration/` and bump the version when changing schema.
- **Penalty IDs are gap-free, and therefore shift on every delete**: `Penalty::delete` compacts the ids of all later rows, and migration 013 renumbered legacy gaps. Don't add an `AUTOINCREMENT` sequence to `penalty.id`; it would reintroduce gaps. Clients must not cache a penalty id across mutations — reload the list after a delete/update (the admin edit button is disabled while the list is stale). A single detail fetch before editing narrows the window further.
- **`/api/penalty/list` is paginated** (`?limit=&offset=`, page size capped at 1000) and returns `X-Total-Count`; every row carries the full `detail`/`history`, so the list can drive the read-only detail modal without a second request. The frontend loads every page in the background at 500 rows per request.
- **`data/`** holds runtime state and secrets (`sqlite.db`, `config.json`, `youtube.secret`). Never commit secrets. On Oreki's host, the guardian's `data/guardian.json`, `guardian.key`, and `guardian.db` are likewise secrets/state and are not part of this service's backups.
- **`logs/`** holds host-local audit JSONL, written by `src/audit.rs` under `AUDIT_LOG_DIR` (default `logs`). It is not part of `data/sqlite.db` backups. Retention is enforced by the app per category (`auth` 3 months, `anonymous`/`coin`/`wheel` 6 months, others forever); the host backup script must not delete audit files (gzip is fine).
- **`.env`** (gitignored) supplies `DISCORD_TOKEN` and `YOUTUBE_TOKEN` (YouTube OAuth client-secret JSON for Device Flow). It is loaded by `cargo dev` (the `dotenv -e .env -- run` alias in `.cargo/config.toml`, backed by `cargo-dotenv`); plain `cargo run` does not read it. On the guardian host, `ANONYMOUS_GUARDIAN_TOKEN` and `ANONYMOUS_GUARDIAN_IDENTITY` may replace the token in `data/guardian.json` and the private key in `data/guardian.key`.
- **Images** are stored in SQLite as BLOBs keyed by UUIDv5 (content-hash-derived) filenames.
- **CORS / API origin** is fixed in two places: the backend allowlist and `BASE_URL` in `web/composables/utils.ts` (switches between `127.0.0.1:8080` dev and `api.mercuryland.pp.ua` prod).

## Git / CI

- `main` is the protected branch; switch back to main first, pull the remote to local, and work on feature branches (e.g. `feat/…`) and open PRs to `main`.
- `.github/workflows/` has three pipelines:
    - `check.yml` (on PR): `cargo fmt --check`, `cargo test`, Docker build, `vue-tsc --noEmit`, Prettier check, `vite build`, and version-consistency check.
    - `publish.yml` (push to `main`): build frontend, deploy to Cloudflare Pages via `wrangler pages deploy`.
    - `build.yml` (on Cargo.toml version bump): multi-stage Docker build → deploy over cloudflared SSH tunnel → `docker load` + restart.
- **Backend changes require a version bump.** `build.yml` only runs when the `Cargo.toml` version changes, so a merged Rust change without a bump is never rebuilt or deployed. Any PR that touches backend code must bump `Cargo.toml`, `package.json`, and `package-lock.json` together. Use a patch bump for fixes and optimizations; reserve minor bumps for substantial features.
- **One logical change per commit.** Split unrelated edits into separate commits (feature, refactor, docs, version bump, dependency update) so each commit can be reviewed and reverted on its own; do not bundle a refactor with a feature or a version bump with unrelated changes.
- Commit messages are concise; for fuller background and the complete API/DB/Discord reference, see `README.md`.
