# Vertex panel API

Rust 2024, Axum and PostgreSQL via SQLx.

## Run locally

With PostgreSQL running and a local role that can create databases, run

```sh
createdb vertex_panel
cp .env.example .env
cargo run
```

Set `DATABASE_URL` in `.env` to match your PostgreSQL credentials before starting.
Environment variables override the file. The API binds to `127.0.0.1:8080`
by default and uses up to 10 connections per process. Configure these with
`API_HOST` and `DB_MAX_CONNECTIONS`. Use `RUST_LOG` to change logging.

Startup requires a working connection and applies embedded SQLx migrations.
Add numbered SQL files such as `migrations/0001_users.sql` and rebuild.
There are no domain tables yet.

## Public probes

- `GET /v1/health` returns 200 while the HTTP server is up.
- `GET /v1/ready` runs a PostgreSQL query with a two-second deadline. It returns 200 on success or 503 if the database is unavailable.

Responses include a kaomoji `code`, numeric HTTP `status` and `data`.
Errors provide `data.message`. No authentication is wired up yet.

## Adding a feature

Register routes in `src/api.rs`. Keep HTTP extraction and response mapping in
`src/handlers/<feature>.rs`, business rules in `src/services/<feature>.rs`
and PostgreSQL queries in `src/db/<feature>.rs`. Construct services in
`src/state.rs` using clones of the shared pool. Keep startup and shutdown in
`src/main.rs`.

```sh
cargo fmt --check
cargo check
cargo clippy --all-targets -- -D warnings
cargo test
```

The route tests run without a PostgreSQL server.
