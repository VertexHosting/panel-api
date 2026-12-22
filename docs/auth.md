# Authentication

All routes use `/v1` and the standard `{ code, status, data }` envelope.
Errors put their public message in `data.message`. IDs are decimal strings in JSON.
Send JSON with `Content-Type: application/json`; request bodies are limited to 16 KiB.
Unknown JSON fields are rejected.

## Configuration

The first API process to initialize an empty settings table imports these values.

```dotenv
FRONTEND_URL=http://localhost:3000/
MAIL_PROVIDER=resend
RESEND_API_KEY=
EMAIL_FROM_ADDRESS=
EMAIL_FROM_NAME=Vertex
```

To start with SMTP, replace the provider and API key lines above with the
following settings. Leave both login fields empty for a trusted relay.

```dotenv
MAIL_PROVIDER=smtp
SMTP_HOST=smtp.example.com
SMTP_SECURITY=starttls
SMTP_PORT=587
SMTP_USERNAME=
SMTP_PASSWORD=
```

Resend is the default. SMTP requires a valid certificate for the server host.
`starttls` requires a TLS upgrade before login or delivery and defaults to port
587. `tls` starts with TLS immediately and defaults to port 465. You can override
either port. SMTP-only installations do not require a Resend API key.

After initialization, [panel settings](permissions.md#email-and-frontend) in
PostgreSQL take precedence across all replicas. The API never writes to `.env`.
Each outgoing message uses the URL, sender and active provider credentials from
a single read. Retries reuse that snapshot. The worker never falls back to the
other provider.

When an administrator turns email off, requests for new email links return 403
before replacing existing tokens. Registration and account changes that require
email verification cannot complete. Verified users can still sign in. New IP
checks pause and no new addresses are remembered from these sign-ins. Already
issued links still work. Reactivating a provider resumes the checks. A delivery
failure with a provider enabled does not bypass verification.

The sender must be permitted by your provider. HTTPS is required for the
frontend URL except on localhost. CORS allows the configured frontend origin,
Authorization and Content-Type headers, and the methods used by these routes.

## Public routes

| Method | Route | JSON body | Behavior |
| --- | --- | --- | --- |
| POST | `/auth/setup` | `token`, `password` | Verifies the invited address and sets the first password |
| POST | `/auth/register` | `username`, `name`, `email`, `password`, optional `accepted_tos_version` | Creates an unverified account and queues email; returns 202 |
| POST | `/auth/login` | `email`, `password` | Requires verified email and checks the sign-in IP before issuing a session |
| POST | `/auth/recognize-ip/review` | `token` | Returns the original IP address for review without approving it |
| POST | `/auth/recognize-ip` | `token` | Approves the original IP address once. Sign in again to create a session |
| POST | `/auth/verify-email` | `token` | Consumes an email verification token |
| POST | `/auth/resend-verification` | `email` | Replaces the pending verification token; returns generic 202 |
| POST | `/auth/forgot-password` | `email` | Issues a reset token for eligible verified accounts; returns generic 202 |
| POST | `/auth/reset-password` | `token`, `password` | Sets a new password and revokes all sessions and action tokens |
| POST | `/auth/verify-email-change` | `token` | Confirms a pending email change and revokes all sessions and action tokens |

Closed registration returns 403. [Admin creation](permissions.md#user-administration) remains available.
Open registration returns the same generic response for an existing email. Username
conflicts return 409. Recovery responses do not disclose whether an account is
missing, disabled, deleted or ineligible. Incorrect credentials return 401;
correct credentials for an unverified account return 403.

With email enabled, a correct password from a new IP queues a one-hour
approval link and returns 403 with `data.reason = "unrecognized_ip"`. No
session or cookie is issued. Another attempt within one minute returns 429
with `data.reason = "login_email_cooldown"` and preserves the existing link.
After a minute, a new request replaces the previous link for that account.

Addresses are scoped to one account and expire after 30 days without a
successful password login from that address. Changing a password or email,
disabling an account or deleting it clears trusted addresses and pending
approvals. Existing sessions are unaffected by rollout. The first password
sign-in after upgrading requires approval because previous sessions are
never imported into the trusted address list.

Usernames contain 2–100 ASCII letters, numbers, dots, underscores or hyphens.
Names contain 3–200 characters. Passwords contain at least 15 characters and at
most 1024 bytes; spaces and Unicode are allowed. Passwords are never trimmed.
Emails and usernames are unique case-insensitively. Emails are trimmed and
normalized to lowercase. Supplying `accepted_tos_version` records explicit
acceptance of that version at registration; the API does not invent a version.

A successful login returns:

```json
{
  "code": "(๑>◡<๑)",
  "status": 200,
  "data": {
    "token": "vps_<64 random hexadecimal characters>",
    "token_type": "Bearer",
    "session_id": "<snowflake ID>",
    "expires_at": "<RFC 3339 timestamp>"
  }
}
```

The raw token is returned once. Send it as `Authorization: Bearer <token>`.
Tokens are opaque, not JWTs. Browser clients should keep bearer tokens in memory
and avoid exposing them to third-party scripts. API responses use `Cache-Control:
no-store`; passwords and tokens are never put in request paths or application logs.

## Email links

The frontend needs pages at these paths relative to the saved frontend URL.

- `auth/setup#token=...`
- `auth/verify-email#token=...`
- `auth/reset-password#token=...`
- `auth/verify-email-change#token=...`
- `auth/recognize-ip#token=...`

Read the token from the URL fragment, remove it from browser history, and POST it
to the corresponding API route. The API does not consume tokens on GET requests,
so email scanners cannot consume a link merely by visiting it. A fragment keeps
the token out of ordinary frontend HTTP access logs and referrers.

For IP approval, call the review route first. Show the returned IP and wait
for an explicit confirmation before posting the token to `/auth/recognize-ip`.
The link can be opened on a different network. Only the original sign-in IP
stored alongside the token can be approved.

An email-only invitation uses the verification slot for an unverified account
with no password. Only setup can consume it. Resending verification for that
account issues a replacement setup link. Setup and verification links expire
after 24 hours, reset links after 30 minutes and
email-change links after one hour. Reissuing a token invalidates its predecessor
for that user and purpose. Consumption is atomic and single-use; a token cannot
be used for another purpose. Reset tokens do not verify an unverified account.

The email worker has a bounded in-memory queue and makes up to three attempts.
Resend retries transient errors using the same idempotency key. SMTP retries only
explicit temporary rejections because a timeout may occur after acceptance.
The worker drains on graceful shutdown for up to 45 seconds. A crash or a full
queue can lose an unsent email. Requesting another email creates a new token.
Raw action tokens are
never stored in PostgreSQL, including in an email outbox.

## Profile and sessions

These routes require the bearer header:

| Method | Route | JSON body | Behavior |
| --- | --- | --- | --- |
| GET | `/me` | — | Returns the current profile, without password hashes or token hashes |
| PATCH | `/me` | Optional `username`, `name`; at least one | Updates basic profile fields |
| PUT | `/me/password` | `current_password`, `new_password` | Changes password and revokes all sessions and action tokens |
| POST | `/me/email` | `email`, `current_password` | Sends confirmation to the new address; the current email stays unchanged until confirmation |
| DELETE | `/me` | `current_password` | Soft-deletes the account and revokes all sessions and action tokens |
| GET | `/me/sessions` | — | Lists active sessions with IDs, timestamps, IP, user agent and `current` flag |
| DELETE | `/me/sessions/{id}` | — | Revokes one owned session, including the current session |
| DELETE | `/me/sessions` | — | Revokes every session, including the current session |
| POST | `/auth/logout` | — | Revokes the current session |

Changing a password, resetting a password or confirming an email change requires
logging in again. Session IDs are management handles, never authentication tokens.
Sessions last seven days without sliding renewal. Last-used timestamps are sampled
at most once per minute. Login prunes expired sessions and retains at most 20 active
sessions, favoring recently used sessions. Every authenticated request checks the
session and current account status in PostgreSQL; disabled/deleted/unverified
accounts cannot continue using existing sessions.

Soft-deleted accounts retain their email and username reservations. Account
recovery and retention policies are not implemented.

## API keys

Create a separate key for each integration.

- **Admin → API keys** issues panel keys (`vpa_`) for services such as billing.
  Their permissions stay fixed until expiry or revocation, even if the creator
  loses their roles, changes their password, or leaves the panel.
- **Security → API keys** issues personal keys (`vpk_`) for your own scripts.
  They require `api_keys.create` (bit 185) and follow your account's access.

The key is shown once. Store it in the server's secret store and send it over
HTTPS in the Authorization header. Keep it out of query strings, cookies and logs.

```sh
curl --fail-with-body -H "Authorization: Bearer $VPANEL_API_KEY" \
  "$VPANEL_API_URL/v1/me/permissions"
```

The response shows this key's effective permissions. Panel keys return their
`panel_api_key_id`, null `user_id` and `highest_position`, and an empty role list.
Audit events for changes made with a panel key include `metadata.panel_api_key_id`.

For personal keys, each request uses the intersection of the selected
permissions and the account's current grants.
Workspace access still depends on membership and instance overrides. Losing
`api_keys.create` blocks existing keys while that permission is absent.
Restoring a role can restore access, so revoke a key to permanently retire it.

The **Basic provisioning** preset grants `admin.access`, `locations.view`,
`vnodes.view`, `vnodes.report`, `instances.view` and `instances.create`.
It supports [automatic placement](instances.md#automatic-placement) and
plain instance creation. Add permissions explicitly for optional operations.

| Operation | Additional permissions |
| --- | --- |
| Install a stored blueprint | `blueprints.view`, `blueprints.use`, `instances.reinstall` |
| Import menus | `instances.menus_manage` and/or `instances.app_menus_manage` according to scope, plus `instances.exec` for scripts |
| Set interfaces | `instances.interfaces` |
| Publish ports | `vnodes.networking`, `instances.networking`, `instances.ports` |
| Assign an instance to a customer | `instances.assign` |
| Create a new panel account | `users.view`, `users.create` |
| Suspend and resume access | `instances.suspend`, `instances.unsuspend` |

Panel-wide grants apply to **all** instances, including existing ones. Only
personal keys can use `instance_permissions` for owned or shared instances
or access the owner's profile. Both key types can access the
instance, location, vNode and blueprint APIs, selected user and workspace
lookups, user creation, audit log, help, permission catalog
and effective permissions with the usual checks. Moving personal instances,
favorites, account changes, role and membership management, panel settings,
sessions and key management require a login session.

### Manage keys with a login session

| Method | Path | Result |
| --- | --- | --- |
| GET | `/v1/me/api-keys` | Active keys, display prefixes, timestamps, masks and supported permission catalog |
| POST | `/v1/me/api-keys` | HTTP 201 with `data.key` metadata and the one-time `data.token` starting with `vpk_` |
| DELETE | `/v1/me/api-keys/{id}` | Revokes one of your keys |
| GET | `/v1/api-keys` | Active panel keys, creator names if available and supported permission catalog |
| POST | `/v1/api-keys` | HTTP 201 with `data.key` metadata and the one-time `data.token` starting with `vpa_` |
| DELETE | `/v1/api-keys/{id}` | Revokes a panel key |

Panel key management requires `admin.access` and `panel_api_keys.view`.
Creation also requires `panel_api_keys.create` and revocation requires
`panel_api_keys.revoke`. You can grant only permissions you hold. Each
panel key needs `admin.access` and at least one action. Omit
`instance_permissions` or set it to `"0"`.

Example request body for a panel key with the Basic provisioning preset

```json
{
  "name": "Provisioning",
  "current_password": "<your current password>",
  "expires_in_days": 90,
  "permissions": "89202980809699383452441310063888706620620800"
}
```

Example request body for a key that can read the owner's profile only

```json
{
  "name": "Profile reader",
  "current_password": "<your current password>",
  "expires_in_days": 90,
  "permissions": "2",
  "instance_permissions": "0"
}
```

Use the catalog's decimal string values and combine flags with bitwise OR
using arbitrary-precision integers. Both masks default to zero. Select at
least one permission. Keys cannot inherit Administrator or create keys.
The expiry defaults to 90 days and accepts 1–365 days. Each account can
have 20 active personal keys alongside its normal sessions. The panel can
have 100 active panel keys. The database stores a
SHA-256 digest and display prefix. Creation and revocation produce audit
events. Last use is sampled once per minute.

Signing out, including signing out all devices, leaves keys active.
Password changes and resets, confirmed email changes, account disablement
and deletion revoke the affected account's personal keys. Review panel keys
separately when someone leaves. To rotate, issue a replacement, verify it in the
integration, then revoke the old key.

## Limits and request metadata

Rate limits are backed by PostgreSQL and shared across API processes:

| Operation | Limit |
| --- | --- |
| Registration | 5 per IP per hour |
| Login | 30 per IP and 10 per email per 15 minutes |
| New IP email | One per minute per account while an approval is pending |
| Sign-in review and approval | 30 per IP per route per 15 minutes |
| Resend / forgot password | 10 per IP per route and 3 per email per purpose per 15 minutes |
| Email confirmation | 30 per IP per route per 15 minutes |
| Reset password | 10 per IP per 15 minutes |
| Email-change request | 3 per account per 15 minutes |
| Password change / account deletion / API key creation | 10 per account per 15 minutes, shared |
| Basic profile edits | 30 per account per minute |

Expired rate-limit keys are cleaned in bounded batches. Four password workers
bound Argon2's concurrent resource usage; hashing runs outside Tokio's I/O workers.
Responses use 429 when a rate limit or password-worker limit is reached.

## Client IP addresses

The API uses the TCP peer by default. For a local Caddy proxy connecting to the
API over IPv4 loopback, set `TRUSTED_PROXIES=127.0.0.1` in the API environment
and restart each API replica. Keep the listener private. Leave this setting
empty for direct access. Do not trust addresses shared with untrusted clients.

The setting accepts comma-separated IP addresses and CIDRs. For trusted peers,
the API walks `X-Forwarded-For` from right to left until it reaches the first
untrusted address. A missing, malformed or entirely trusted chain fails the
request. Configure proxies to overwrite or append the real connecting address.
If another proxy such as Cloudflare sits in front of Caddy, configure Caddy
to trust only that provider's proxy networks and pass the resolved client IP
using `header_up X-Forwarded-For {client_ip}`, or configure the full trusted
chain on the API. Check the IP shown in Sessions before rollout.

IP addresses can be shared or change over time. This check is an additional
login precaution. The password is still required.

## Storage and future authentication methods

Passwords use Argon2id v19 with unique random salts (PHC encoding). Session and
verification tokens contain 32 cryptographically random bytes; PostgreSQL stores
only their SHA-256 digests. Account mutations lock the user before changing
credentials, sessions or verification tokens to serialize concurrent operations.

`verification_tokens.purpose` supports `verify_email`, `reset_password`,
`change_email` and `verify_ip`. Session and verification rows use snowflake primary keys.
Password hashes are nullable to leave room for future passwordless accounts;
registration still requires a password and password login rejects accounts without
one. Password verification, action tokens, session issuance and HTTP transport
are separated so additional authentication methods can be introduced later.

2FA, passkeys and OAuth2 are not implemented. Current profile and session routes
use the role/bitfield permission system described in [permissions.md](permissions.md).
Default grants preserve normal self-service behavior. Current-session logout
and public recovery remain available without permission grants.

## HTTPie example

```sh
http POST :22016/v1/auth/register \
  username=adrian name=Adrian email=you@example.com \
  password='a long unique password here'

# Read the token from the verification email
http POST :22016/v1/auth/verify-email token='<verification token>'

http POST :22016/v1/auth/login \
  email=you@example.com password='a long unique password here'

http GET :22016/v1/me 'Authorization:Bearer <session token>'
http GET :22016/v1/me/sessions 'Authorization:Bearer <session token>'
http DELETE :22016/v1/me/sessions/<session-id> 'Authorization:Bearer <session token>'
```

### Browser sessions

The panel sends `X-VPanel-Client: web` and fetch credentials `include`.
Login then sets a host-only `vpanel_session` cookie with HttpOnly, SameSite=Lax,
Path=/ and a Max-Age matching the session expiry. The browser response omits the
raw token. Existing bearer clients retain their JSON token flow.

Cookie-authenticated mutations and browser login require the custom header and
an Origin exactly matching the saved frontend URL's origin. Credentialed CORS
and browser WebSocket handshakes use the same check. Secure is enabled except for
the local origins http://localhost:3000 and http://127.0.0.1:3000. Production must use HTTPS
and deploy the frontend/API on the same site for SameSite=Lax cookies.
Logout, account deletion, password changes and all-session revocation clear the
cookie on success. Individually revoked sessions are rejected by the database.
