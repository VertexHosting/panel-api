# Vertex panel API

[Join the Vertex Discord](https://discord.gg/F3jstWeYyK)

> **Source available for inspection only.** Under the [license](LICENSE),
> you need the licensor's prior written permission to build, run, modify or
> redistribute this project. Commercial use requires a separate written agreement.

Rust 2024, Axum and PostgreSQL via SQLx.

The main binary lives in `crates/vpanel-api`. The workspace also includes
[`vertex-theme`](crates/vertex-theme), the Rust library that reads and validates
[vPanel theme packages](docs/themes.md).
Run Cargo commands from the workspace root.

## Install on Linux

With permission to run the software, use the [guided installer](https://vpanel.vertexapp.net/installer)
for vPanel, vNode or both. You can [preview the steps](docs/install.md#guided-setup)
before making changes.

```sh
curl -fsSL https://vpanel.vertexapp.net/installer | bash
```

Each **vNode host** needs [Incus](https://linuxcontainers.org/incus/docs/main/installing/)
installed and running to manage containers and virtual machines. The interactive
vNode installer can set up Incus through APT. You can skip Incus on a host that
only runs the vPanel API and frontend.

From an API checkout, use `bash install.sh --nightly` for the latest successful
main builds of the API and frontend. Use `bash install.sh --nightly --update`
to upgrade. The older `--main` flag is an alias for `--nightly`.
Public downloads use curl and require no GitHub account.

The API listens on `127.0.0.1:22016` and the frontend on `127.0.0.1:22017`.

The [installation guide](docs/install.md) covers PostgreSQL, first sign-in,
upgrades, unattended installs and versioned releases.

## Run locally

With PostgreSQL running and a local role that can create databases, run

```sh
createdb vertex_panel
cp .env.example .env
# Set DB_DSN, email settings and encryption keys in .env
cargo run -p vpanel-api
```

Set `DB_DSN` in `.env` to match your PostgreSQL credentials before starting.
Environment variables override the file. The API binds to `127.0.0.1:22016`
by default and uses up to 10 connections per process. Configure these with
`API_HOST` and `DB_MAX_CONNECTIONS`. Use `RUST_LOG` to change logging.

Behind a reverse proxy, [configure trusted proxies](docs/auth.md#client-ip-addresses)
before enabling public traffic. Otherwise all users behind the proxy appear to
sign in from the proxy's address, which defeats new-IP verification.

## Database migrations

vPanel embeds the `up.sql` files in `db/migrations` at build time. On startup,
including local ownership commands, it initializes dbox's `schema_migrations`
table if needed and applies pending migrations before leasing a worker ID.
The deployed binary needs only the configured PostgreSQL database and permissions
to apply any pending changes. No dbox executable or SQL files are needed at runtime.

A PostgreSQL advisory lock serializes concurrent vPanel starts. All pending
migrations and their history records commit together. If a migration fails,
startup stops and the batch rolls back.

Use dbox from the workspace root to create migrations and inspect their status.
Rebuild the API after adding a migration. vPanel skips migrations already
recorded by directory ID. If an applied script changes, vPanel logs a warning
and leaves the database unchanged for that migration.

```sh
./dbox make <name>
DB_TYPE=postgres ./dbox status
```

## Authentication setup

Configure `FRONTEND_URL`, `EMAIL_FROM_ADDRESS`, `EMAIL_FROM_NAME` and your
[email provider](docs/auth.md#configuration) before the first start. Choose
Resend or SMTP. The API imports these once into PostgreSQL and encrypts the
credentials. Use **Administration → Panel config → Email and frontend** for
subsequent changes. All replicas must share a database and encryption keyring.
Email verification is required before login, so choose an authorized sender.

See [docs/auth.md](docs/auth.md) for request bodies, frontend email links, session
behavior and security limits.

## Frontend extensions

Install a `.vpx` once for all replicas. PostgreSQL stores the package, its
assets and user grants. [Set up the isolated asset host and try Billing](docs/extensions.md).
Set the public origin once in **Administration → Extensions → Set up hosting**.
All API replicas read it from PostgreSQL. The separate asset listener defaults to
`127.0.0.1:22018` and serves no packages until you set an origin.

## Outbound webhooks

Open **Administration → Webhooks** to preview an event, connect an HTTPS endpoint
and inspect deliveries. See [webhook setup and signatures](docs/webhooks.md) for
subscription filters, API routes and retry behavior.

## Roles and permissions

After registering and verifying your account, bootstrap ownership explicitly:

```sh
cargo run -p vpanel-api -- --bootstrap-owner owner@example.com
```

There is no first-signup admin shortcut. Owner is fixed at position 0 and @everyone
stays last. Custom role positions remain contiguous through transactional moves.
Permissions are decimal-string bitfields, including flags above bit 64.

See [docs/permissions.md](docs/permissions.md) for role CRUD, member assignments,
hierarchy rules, ownership transfer, permission flags and audit routes.

## vNode inventory, monitoring and encryption

Configure `ENCRYPTION_KEYS` and `ENCRYPTION_ACTIVE_KEY_ID` alongside the existing
settings before starting. The keyring must retain the keys used by stored credentials.

Location/vNode CRUD, write-only token rotation and encryption-key rewrap are
permission-protected. Each API process checks registered nodes every 30 seconds.
Separate permissions control health, system reports, guest metrics and network
diagnostics. Additional permissions control bridge and pool creation, updates,
deletion and reconciliation. New bridges default to dual stack with IPv6 first. See [docs/vnodes.md](docs/vnodes.md) for routes, history retention,
endpoint policy, encryption configuration, key rotation and auditing.

## Instances

See [instance management](docs/instances.md) for creation, imports, customer assignments,
guest access, console connections and file transfers. [Workspaces](docs/workspaces.md)
cover shared ownership of instances, invitations and per-member access.

## In-app Help

`GET /v1/help` returns the signed-in member’s guide catalog. Each record includes
its topic, URL slug, search keywords and Markdown. The API includes the
administrative guides only when the member has `admin.access`.

Edit the [guide files](docs/help) and register new slugs in
[the Help handler](crates/vpanel-api/src/handlers/help.rs). Start each guide
with an H1 and a one-paragraph summary. Use H2s for the table of contents.
The API embeds these files at compile time. Rebuild and restart it after edits.

## Public probes

- `GET /v1/health` returns 200 while the HTTP server is up.
- `GET /v1/ready` runs a PostgreSQL query with a two-second deadline. It returns 200 on success or 503 if the database is unavailable.

Responses include a kaomoji `code`, numeric HTTP `status` and `data`.
Errors provide `data.message`. See [authentication](docs/auth.md) for registration,
login, verification, recovery, profile and session routes.
Create a [panel API key](docs/auth.md#api-keys) under **Admin → API keys**
for shared services such as billing. Use **Security → API keys** for personal scripts.

The [FOSSBilling module](integrations/fossbilling/Servicevpanel/README.md) connects
orders to vPanel for automatic placement, account assignment and suspension.

## Postman

Import [the complete collection](postman/vPanel.postman_collection.json) and optionally
[the local environment](<postman/vPanel Local.postman_environment.json>).
See [postman/README.md](postman/README.md) for credentials, automatic token capture,
owner bootstrap and multi-account/session workflows.

## Adding a feature

Follow the [Vertex conventions](<Vertex Coding Conventions.md>). Search for
`list_users` to trace a complete request under `crates/vpanel-api/src`.

| File | Responsibility |
| --- | --- |
| [routes/users.rs](crates/vpanel-api/src/routes/users.rs) | Map the HTTP method and path to the handler. |
| [handlers/users.rs](crates/vpanel-api/src/handlers/users.rs) | Read the request, require access and return the response. |
| [services/users.rs](crates/vpanel-api/src/services/users.rs) | Put account operations on `UserService`. |
| [db/users.rs](crates/vpanel-api/src/db/users.rs) | Run the SQL and decode rows. |

For login, start in [AuthService::login](crates/vpanel-api/src/services/auth.rs).
The decision to request IP verification lives there. The email copy and token
handling live in [auth/verification.rs](crates/vpanel-api/src/services/auth/verification.rs).

Mount feature routers in [routes.rs](crates/vpanel-api/src/routes.rs). Use
`admin_routes` for administrative endpoints. Construct shared services in
[services.rs](crates/vpanel-api/src/services.rs) and access them through
`state.services`. Startup lives in [main.rs](crates/vpanel-api/src/main.rs).

Run the same checks as CI before pushing.

```sh
cargo +stable fmt --all -- --check
cargo +stable run --locked -p check-conventions
cargo +stable clippy --locked --workspace --all-targets -- -D warnings
cargo +stable test --locked --workspace
```

The [convention checker](tools/check-conventions/src/main.rs) reads the Rust syntax
throughout `crates/vpanel-api/src`. It checks matching route and handler files,
service placement, declaration order, duplicate handlers and generic names.
Review business logic and naming for clarity by hand. The existing route
test runs without a PostgreSQL server.

## IDs

Use snowflake IDs for all panel entities, generated through the shared `IdService`.
Store IDs as PostgreSQL `BIGINT` (`i64`) and expose them as decimal strings in JSON
to avoid JavaScript precision loss. External systems keep their own identifiers.

The ID service is split into `services/ids.rs` (shared handle), `generator.rs`
(checked timestamps and sequences), `lease.rs` (ownership and heartbeat), and
`error.rs` (typed errors). SQL stays in `db/worker_ids.rs`. Response envelopes,
kaomoji constants and HTTP errors live in separate files under `response/`.

Worker IDs are leased automatically from PostgreSQL (0–1023), with no worker ID
configuration. Leases last 60 seconds and renew every 20 seconds; database operations
have a five-second timeout. A renewal failure disables ID generation and initiates
API shutdown. Local expiry checks also reject IDs if the heartbeat stalls.

Each worker reserves an upper timestamp bound in PostgreSQL. That bound survives
release and crashes; a worker cannot be reused until database time passes it.
Generation stays within the reserved range and rejects clock rollback, timestamp
overflow and per-millisecond sequence exhaustion. Call `IdService::next()` and
propagate failures. Cloned services share one generator. The fixed epoch is
2026-01-01 UTC and must never change after storing IDs. Keep clocks synchronized;
clock skew can temporarily prevent generation. The database lease table and its
reserved timestamps must not be reset while IDs or API processes exist.
