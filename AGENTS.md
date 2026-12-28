# AGENTS.md

This file guides Claude Code or other AI coding agents when working in this repository.

## Project

**水星樂園 (Mercury Land)** — the official fan-community site for Malaysian streamer 惡靈 Oreki. It combines a VOD archive, a live-stream "penalty" tracker, a virtual economy (水星幣 / Mercury Coin) earned from YouTube live-chat, a Discord bot, a lucky-wheel, and a leaderboard. One Rust binary runs three concurrent tasks; a Vue 3 SPA is the frontend.

- Frontend: Vue 3 (`<script setup>` SFC) + TypeScript, Vite 7, vue-router 4, Vuestic UI 1.10 (dark theme), Tailwind CSS 3 + SCSS, axios, vue-echarts/echarts, @vicons.
- Backend: Rust (edition 2024), actix-web 4, rusqlite 0.32 (bundled SQLite) + r2d2 + sea-query, poise/serenity (Discord), google-youtube3 (YouTube Data API v3), JWT (HMAC-SHA256).
- Database: single SQLite file `data/sqlite.db`, WAL mode, migrations via `PRAGMA user_version` (currently v14). `PRAGMA foreign_keys=ON` is enabled per connection, though no FK constraints are declared yet.
- License: Apache 2.0.

## Commands

### Backend (Rust)

```sh
cargo dev                # dev server with .env loaded (requires cargo-dotenv)
cargo run                # dev server on 0.0.0.0:8080 (env vars must already be set)
cargo build --release    # -> target/release/mercury_land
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

Single tokio binary (`src/main.rs`) runs three restarted tasks plus a detached daily audit-maintenance task; on error each restarted task logs and retries after 60s; Ctrl+C triggers graceful shutdown:

1. **`webpage::run`** — actix-web API on :8080, 32 routes under `/v1`, CORS allowlist `localhost:5173` + `mercuryland.pp.ua`.
2. **`discord::run`** — poise/serenity bot, slash commands (all Traditional Chinese).
3. **`youtube::run`** — YouTube live-chat listener, polls every 60s, awards Mercury Coin. Authentication is the Google authorization-code flow's offline refresh token: `run()` reads `data/youtube.secret` (an `AuthorizedUserSecret` JSON written by the listener authorization flow, see the linking bullet below) and builds `AuthorizedUserAuthenticator`; a missing/invalid file DMs `admin[0]` (once per process) and returns `Err` so the 60s restart loop retries after re-authorization.

Source layout:

- `src/webpage/` — API modules (`auth`, `wheel`, `video`, `penalty`, `profile`, `leaderboard`, `setting`, `image`; `anonymous` is deprecated and no longer compiled); routes registered in `mod.rs`.
- `src/database/` — SQLite access layer (`user`, `video`, `penalty`, `image`, `config`, `link_cooldown`, `coin_transaction`; `anonymous` deprecated) + `migration/` (15 sequential SQL files).
- `src/coin/` — Mercury Coin rules and chat-command handling.
- `src/discord/`, `src/youtube/` — bot and live-chat listener.
- `src/config.rs`, `src/error.rs`, `src/lib.rs` — config, error type, module root.
- `src/audit.rs` — thread-safe JSONL audit writer; one daily file per category under `AUDIT_LOG_DIR` (default `logs`). An in-process daily task (`maintenance_loop`, at startup and every 24h) first releases every open per-category handle whose date is not today, so a pruned or externally renamed file's inode is not pinned; it then compresses every closed day's `*.log` into a `*.log.gz` sibling (never today's file — it is still being appended to; written to `*.log.gz.tmp` and renamed into place, with the original removed only after the rename) before pruning expired files. Retention: `auth` 3 months, `coin`/`wheel` 6 months, all others forever; both `.log` and `.log.gz` are pruned and read. The read-only viewer API (`GET /v1/audit/list`) is admin-only, takes an inclusive `from`/`to` range (max 366 days; legacy `date` still accepted), and reads `AUDIT_LOG_DIR`.
- `web/` — SPA: `router.ts` (15 page routes, a `/setting` → `/settings` backward-compatible redirect, and a catch-all 404 page; `/settings/audit` is an admin-only audit viewer reached from the settings page and not in the main nav), `components/` (per-feature folders), `composables/`, `assets/data/` (static JSON).

## Conventions

- **UI text, Discord commands/responses, and (historically) docs are Traditional Chinese.** Match that language when writing user-facing strings.
- **Version sync is mandatory**: `Cargo.toml` and `package.json` must carry the same version; CI (`check.yml`) fails otherwise. Bump both together.
- **The app version follows the backend, not the frontend.** The frontend deploys to Cloudflare Pages on every push to `main` (`publish.yml`) and stamps its own build id (`<package version>-<YYYYMMDD>+<unix>`), so a frontend-only change never bumps the app version — not even a patch. `build.yml` only rebuilds the Docker image when the `Cargo.toml` version line changes, so a backend change needs a bump to actually ship.
    - same module, any size → **patch**
    - cross-module, fewer than 5 Rust files touched → **patch**
    - cross-module, 5 or more Rust files touched → **minor**
    - cross-module large refactor / architecture-level change → **major** (rare)
    - "Module" means one feature (VOD, audit, coin, wheel, leaderboard, penalty, settings): its `web/components/<x>` + composables plus `src/webpage/<x>` and `src/database/<x>`. Changing both halves of the same feature is still one module.
    - Bump all four files: `Cargo.toml`, `package.json`, `Cargo.lock` (`[[package]] mercury_land`), `package-lock.json` (two spots). CI only compares the first two, but leaving the others behind is sloppy.
- Formatting: `cargo fmt` (Rust), Prettier with `tabWidth: 4` (Vue/TS/CSS). No prettier/lint config beyond that.
- Vue components use `<script setup>` + TypeScript; composables live in `web/composables/` as `*.ts` with a colocated `*.test.ts`.
- Frontend path aliases (defined in both `vite.config.ts` and `vitest.config.ts`): `@` → `./web`, `@assets` → `./web/assets`, `@styles` → `./styles`, `@components` → `./web/components`, `@composables` → `./web/composables`. Keep both configs in sync.
- **Static images use WebP** — a long-standing (~2024) convention: convert PNG/JPEG sources to `.webp` and reference the `.webp` in components. Keep them under `web/assets/` and import via the `@assets` alias.
- Rust modules are declared in `src/lib.rs`; binary entry is `src/main.rs`.
- **Audit logging**: instrument at the domain call site (web handler, Discord command, coin/YouTube path), never in `src/database/*`, so each event is recorded once. Web writes use `webpage::with_transaction_value_audited`; its closure returns `(value, Vec<AuditRecord>)` and the records are emitted only after the commit succeeds. Discord/coin/YouTube code calls `audit::record(...)` immediately after `transaction.commit()` and before any long `.await`. Records append to daily `{category}-YYYY-MM-DD.log` files under `AUDIT_LOG_DIR` (default `logs`, relative to the working directory); retention is enforced in-process per category (`auth` 3 months, `coin`/`wheel` 6 months, others forever). The host backup script must not delete audit files (it may still gzip them), because it would override this policy. Audit failures are logged and swallowed — never let auditing fail a business operation.
- **Frontend HTTP**: all requests to the Mercury Land API go through the shared axios instance in `web/composables/axios.ts` (it injects the Bearer token and rejects URLs outside `/v1/`). Raw `fetch` is only for third-party/external services, so the JWT is never sent to another origin.

## Testing

- **Frontend**: Vitest, `environment: "jsdom"`, setup file `web/test/setup.ts` mocks `vuestic-ui`'s `useToast` (keeps composable tests out of Vue's plugin context). Tests included via `web/**/*.test.ts`, colocated with the code under test.
- **Backend**: inline `#[cfg(test)]` unit tests in the modules themselves.
- New logic should include tests; `npm test` and `cargo test` are the gate (plus `vue-tsc --noEmit` for type-checking, run as part of CI).

## Gotchas

- **JWT secret is randomly generated on every boot** — server restart invalidates all sessions; admins re-login. This is intentional (no permanent admin session).
- **Web JWTs carry the Discord identity and admin flag** (`discord_id` and `admin` claims, plus the login-time personalization claims `username`, `avatar` and `youtube` — the Discord username, avatar hash and the first non-revoked YouTube connection on the account; legacy tokens default them to empty/`None`), so admin identity comes from the token rather than a per-request lookup. When a token lacks a `username` (the legacy code login, or tokens minted before the claims existed), both the code login and `POST /v1/auth/tick` query Discord with the bot token (`auth::profile::discord_profile`) to backfill `username`/`avatar` into the claims, keeping them empty when the lookup fails; tokens that already carry a `username` are renewed without re-querying Discord. Sessions last 24 hours (`SESSION_DURATION_SECS`). Admin-only handlers call `auth::verify_admin` / `auth::extract_admin_claims` and require `admin: true`; `claims_from_token` remains for any valid token (`tick`, `logout`). `POST /v1/auth/tick` recomputes `admin` from `CONFIG.discord.admin.contains(&discord_id)` instead of copying it, so allowlist changes take effect within one 10-minute tick. `POST /v1/auth/logout` revokes the token in memory until its expiry; the revocation map is cleared on restart along with every session.
- **Admin auth** uses Discord OAuth2 (authorization code flow): `GET /v1/auth/discord/start` stores a single-use 10-minute state and redirects to Discord (`scope=identify connections`); `GET /v1/auth/discord/callback` exchanges the code, fetches the Discord user profile (ID, `username`, `avatar`) and the first non-revoked YouTube connection, sets `admin = CONFIG.discord.admin.contains(&discord_id)`, signs the 24-hour JWT (`iat`, `exp`, `discord_id`, `admin`, `username`, `avatar`, `youtube`), writes `auth.login` audit (`via: "discord_oauth"`), and redirects to `{WEB_ORIGIN}/auth/callback#token=<jwt>`. `data/config.json`'s `discord.admin` is the only admin allowlist; there is no admin-list management UI. The legacy 8-digit `/auth` command + `POST /v1/auth/login` flow is kept temporarily as a fallback and signs `admin: true`. Missing OAuth env config makes the endpoints return 503 (never panic).
- **YouTube channel linking** uses two OAuth paths that share one binding service (`src/webpage/auth/link.rs`): `POST /v1/link/start` (any valid JWT — `auth::extract_claims`, admin not required; body `provider: "discord" | "google"`) creates a one-time `LinkIntent` (10-minute TTL, single use, expired entries pruned on insert/take) bound to the JWT's `discord_id` and returns the provider's authorize URL. The **Discord path** (`scope=identify connections`, same `DISCORD_OAUTH_REDIRECT_URI` callback as login) finishes in the existing `GET /v1/auth/discord/callback`: when the state is not a login state it is consumed as a link intent, the callback reads `GET https://discord.com/api/v10/users/@me/connections` and binds the first non-revoked `type == "youtube"` connection. The **Google path** is `GET /v1/auth/google/callback` (client credentials from `CFG_YOUTUBE_TOKEN`, redirect URI from `GOOGLE_OAUTH_REDIRECT_URI`, channel from `channels?mine=true`). Both redirect to `{WEB_ORIGIN}/link/result?status=&reason=&channel=` (frontend `web/components/link/` + `web/composables/linkResult.ts`); the DB binding and `user.link` audit live in `link::link_channel` (runs via `with_transaction_value_audited`). **Binding cooldown is enforced server-side**: a successful bind also writes the time into the `link_cooldown` table, and the same Discord account cannot bind again within 2 hours — unlinking does not reset the window. `link_channel` reads `last_linked_at` inside the binding transaction and returns `ServerError::Conflict("link_cooldown")` before writing or auditing anything when the window is still running; on success it upserts `last_linked_at = now` in the same transaction. The OAuth callbacks map that conflict to `/link/result?status=error&reason=cooldown`. The Discord `/link` command no longer uses a poise cooldown; it reads `last_linked_at` up front and replies ephemeral with the remaining minutes.

**YouTube listener authorization** (replaces the removed Device Flow): `POST /v1/auth/google/listener/start` (admin only — `auth::extract_admin_claims`) creates a one-time `ListenerState` (10-minute TTL, single use, expired entries pruned on insert/take, same pattern as link intents) and returns a Google authorize URL with `access_type=offline&prompt=consent` so a refresh token is always issued. The shared `GET /v1/auth/google/callback` tries the state as a link intent first, then as a listener state, else 403. The listener branch writes the refresh token to `data/youtube.secret` as an `AuthorizedUserSecret` JSON (`type: "authorized_user"`, mode 0600, temp file + rename), emits an `auth.youtube_listener_authorized` audit (`Actor::system("youtube_listener")`), and redirects to `/link/result?status=ok&listener=1`; failures redirect with `reason=exchange_failed` / `no_refresh_token` / `link_failed`. `GET /v1/auth/google/listener/status` (admin only) reports the previous authorization as `authorized_at` (RFC 3339) derived from `data/youtube.secret`'s file mtime, or `null` when the file does not exist; the settings card uses it to show 上次授權 and reword the button to 重新授權 YouTube 監聽器.

- **All SQLite access goes through `webpage::with_transaction_value` (or `webpage::run_blocking`)** so the synchronous `rusqlite` work runs on the blocking pool instead of an actix worker thread. The closure must return `Send + 'static` data; build the `HttpResponse` afterwards.
- **No foreign-key constraints** — all cross-table relations are implicit/logical. Enforcement (`PRAGMA foreign_keys=ON`) is on, so add FKs deliberately and migrate existing data first.
- **Anonymous feature is deprecated** — `src/webpage/anonymous/`, `src/discord/anonymous.rs` and `src/database/anonymous.rs` are intentionally excluded from compilation; keep the files, don't re-enable without a product decision. The guardian two-bot escrow design (PR #323, closed unmerged) was evaluated and rejected: the streamer's own no-code Discord Bot Maker bot is the existing trust anchor and already sees every anonymous submission, so escrowing the identity mapping to the streamer — who would remain the sole key-holder and would also have to deploy and run a CLI bot — adds complexity without delivering real on-demand decryption. Don't re-propose unless those constraints change (e.g. the trust anchor moves, or someone willing to operate the guardian takes over that side).
- **Migrations** are applied by comparing `PRAGMA user_version`; add a new sequential file under `src/database/migration/` and bump the version when changing schema.
- **Penalty IDs are gap-free, and therefore shift on every delete**: `Penalty::delete` compacts the ids of all later rows, and migration 013 renumbered legacy gaps. Don't add an `AUTOINCREMENT` sequence to `penalty.id`; it would reintroduce gaps. Clients must not cache a penalty id across mutations — reload the list after a delete/update (the admin edit button is disabled while the list is stale). A single detail fetch before editing narrows the window further.
- **`/v1/penalty/list` is paginated** (`?limit=&offset=`, page size capped at 1000) and returns `X-Total-Count`; every row carries the full `detail`/`history`, so the list can drive the read-only detail modal without a second request. The frontend loads every page in the background at 500 rows per request.
- **`data/`** holds runtime state and secrets (`sqlite.db`, `config.json`, `youtube.secret`). Never commit secrets.
- **`logs/`** holds host-local audit JSONL, written by `src/audit.rs` under `AUDIT_LOG_DIR` (default `logs`). It is not part of `data/sqlite.db` backups. The app's daily maintenance task releases stale open handles, compresses every closed day (`*.log` → `*.log.gz`, never today's file, temp file + rename, original removed only after the rename), then enforces retention per category (`auth` 3 months, `coin`/`wheel` 6 months, others forever); the host backup script must not delete audit files (gzip is fine).
- **`.env`** (gitignored) supplies `DISCORD_TOKEN`, `YOUTUBE_TOKEN` (YouTube OAuth client-secret JSON, shared by the listener authorization and the Google link flow's client credentials), and Discord OAuth settings: `DISCORD_OAUTH_CLIENT_ID`, `DISCORD_OAUTH_CLIENT_SECRET`, `DISCORD_OAUTH_REDIRECT_URI`, plus `GOOGLE_OAUTH_REDIRECT_URI` (required for the Google link path and listener authorization; missing config → 503) and optional `WEB_ORIGIN` (default `https://www.mercuryland.pp.ua`). OAuth settings are read lazily per request and returned as `Result` (missing config → 503). It is loaded by `cargo dev` (the `dotenv -e .env -- run` alias in `.cargo/config.toml`, backed by `cargo-dotenv`); plain `cargo run` does not read it.
- **Images** are stored in SQLite as BLOBs keyed by UUIDv5 (content-hash-derived) filenames.
- **CORS / API origin** is fixed in two places: the backend allowlist and `BASE_URL` in `web/composables/utils.ts` (switches between `127.0.0.1:8080` dev and `api.mercuryland.pp.ua` prod).
- **CI only compiles Linux — gate every platform-specific API.** `check.yml`'s Docker build, clippy, `cargo test`, and the prod image all run Linux, so Unix-only code passes CI and then breaks Windows dev builds. This bit `src/webpage/auth/google.rs` once: `OpenOptionsExt::mode` was not cfg-gated, and every Windows build of the lib failed from then on. The maintainer develops on Windows, so a Windows-broken lib blocks local dev even with green CI. Put `std::os::unix::*` imports and calls behind `#[cfg(unix)]` with a deliberate non-Unix fallback (see the `youtube.secret` writer and its `#[cfg(unix)]` test), and call it out in the PR description when you touch platform-specific code.

## Production hosting

Host-side details that are not captured by CI or the repo itself:

- Prod runs the `mercury` container from `/home/champsing/custom_apps/mercury/docker-compose.yml`; `data/` and `logs/` are host-mounted (`/mercury/data`, `/mercury/logs`) with `AUDIT_LOG_DIR=/mercury/logs`.
- `build.yml` deploys only when the `Cargo.toml` version changes: build image → `docker load` → `../restart_docker_compose.sh` over the cloudflared SSH tunnel. A plain `docker compose restart` keeps the old image — verify with `docker inspect mercury --format '{{.Image}}'` vs `docker image inspect mercury:latest --format '{{.Id}}'`, and recreate with `docker compose up -d --force-recreate` if they diverge. The compose file must keep a single `environment:` block; a duplicate key fails the deploy with a YAML parse error.
- The host `backup.sh` (same directory) snapshots `data/sqlite.db` at 0/8/16 and syncs gzipped copies to Cloudflare R2. It contains R2 credentials, so it is intentionally not committed or backed up. It must not delete audit files (gzip is fine — see the audit policy above).
- Cloudflare Pages (`publish.yml`) 301s the apex to `www.mercuryland.pp.ua` and serves the SPA `index.html` with **HTTP 200** for unknown paths (soft 404; there is no `_redirects` file). Client-side 404 routing is not a real 404 — a hard 404 for SEO needs hosting-level config, not a router change.

## Git / CI

- `main` is the protected branch; switch back to main first, pull the remote to local, and work on feature branches (e.g. `feat/…`) and open PRs to `main`.
- `.github/workflows/` has three pipelines:
    - `check.yml` (on PR): `cargo fmt --check`, `cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious`, `cargo test`, Docker build, `vue-tsc --noEmit`, Prettier check, `npm test`, `vite build`, and version-consistency check.
    - `publish.yml` (push to `main`): build frontend, deploy to Cloudflare Pages via `wrangler pages deploy`.
    - `build.yml` (on Cargo.toml version bump): multi-stage Docker build → deploy over cloudflared SSH tunnel → `docker load` + restart.
- **Backend changes require a version bump.** `build.yml` only runs when the `Cargo.toml` version changes, so a merged Rust change without a bump is never rebuilt or deployed. Any PR that touches backend code must bump `Cargo.toml`, `package.json`, and `package-lock.json` together. Use a patch bump for fixes and optimizations; reserve minor bumps for substantial features.
- **One logical change per commit.** Split unrelated edits into separate commits (feature, refactor, docs, version bump, dependency update) so each commit can be reviewed and reverted on its own; do not bundle a refactor with a feature or a version bump with unrelated changes.
- Commit messages are concise; for fuller background and the complete API/DB/Discord reference, see `README.md`.

## Agent working preferences

Standing preferences for any agent working in this repo, on any machine. Durable knowledge belongs in this file (or in commit/PR descriptions), never in per-machine agent memory — memory does not sync between machines; a `git pull` does.

- **Batch UI verification**: run the verify-ui skill once every three UI changes, never after each edit — on the third change run the static gate (Prettier, `vue-tsc`, Vitest) plus one visual batch at 390/768/1440 covering only the touched pages.
- **Delegate work to subagents by default**: split any large task (multiple features, modules, or files) into independent, non-overlapping pieces and hand them to subagents — edits, large reads, and broad searches. The main thread plans, briefs, integrates, reviews diffs, and runs final verification. Brief each subagent with exact files, spec, and the checks to run; ask for test output; verify their work before committing. Keep concurrent agents modest (~5).
- **Keep the main context lean**: do not pull large files (`README.md`, logs, long source files), images, or multi-file sweeps into the main context — send a subagent and ask for file:line references plus a short summary; for targeted code use `Grep` + `Read` with `offset`/`limit`.
- **Start a new session per feature or PR** instead of running one long conversation; avoid bare "go ahead" approvals in an already large (>100K-token) context — re-brief in a fresh session with the spec.
- **GitHub operations use `gh` + `git`** — no GitHub MCP server (token-heavy, limited toolset).
- **No screenshots in PR bodies** — describe visual changes in prose instead.
