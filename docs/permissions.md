# Roles and permissions

Roles grant access to panel features and set the limits for personal and
shared instances. Grants combine across roles using bitwise OR in each scope.
In the role hierarchy, **position 0 is highest**.

## Bootstrap and ownership

1. Start the API. It applies pending migrations automatically.
2. Register an account and verify its email.
3. Run this explicit local command:

```sh
cargo run -p vpanel-api -- --bootstrap-owner owner@example.com
```

This command requires an existing verified, active account. The first signup gets
no administrative access. Bootstrap can run while the API is serving requests and
is idempotent. Running it for another verified account deliberately adds another
Owner. Standard application configuration in `.env` is required for these commands.

To transfer one owner's membership to another existing verified, active account:

```sh
cargo run -p vpanel-api -- --transfer-owner old-owner@example.com new-owner@example.com
```

The target receives ownership before the source loses it, in the same transaction.
Other owners are unaffected. A disabled/deleted source can be transferred by the
trusted local operator; the destination must be active. Neither command is exposed
through HTTP. Existing sessions see the changed permissions on their next request.

## System roles and positions

Startup initializes two roles exactly once, using snowflake IDs:

- `Owner`: position 0, fixed `Administrator` grant. Cannot be edited, moved,
  assigned, removed or deleted through the HTTP API.
- `@everyone`: implicit for every account, always last. It provides normal profile,
  own-session and permission-catalog capabilities. It cannot be explicitly assigned,
  removed, renamed, moved or deleted. Only owners can edit its permission grants;
  it can never receive `Administrator`.

Custom roles fit between these roles. Their positions are always contiguous:
`0, 1, 2, …, n-1`. Insertions shift the suffix, moves shift the intervening range,
and deletions close the gap. A PostgreSQL transaction lock serializes hierarchy
and membership changes across API processes. Deferred uniqueness and a deferred
constraint trigger independently reject duplicate positions, gaps, or misplaced
system roles at commit. A failed operation rolls back completely.

The role limit is 1000, including the two system roles. Role IDs are identities;
names are display metadata and may be duplicated. A custom role named Owner does
not become the protected system role.

Owner accounts cannot be deleted through profile management. Transfer ownership
locally first. This prevents accidental deletion of the last owner through the API.

## Permission semantics

Each role carries two independent bitfields. Both are nonnegative decimal **strings**.

| Field | Role editor | Where it applies |
| --- | --- | --- |
| `permissions` | Panel grants and **All instances** | Panel features and administrative instance routes |
| `instance_permissions` | **Own & shared** | Personal and workspace instances under `/me/instances` |

The server uses arbitrary-width integers and stores exact integers in PostgreSQL
`NUMERIC`. The input bound is 4096 bits; values are not limited to 32 or 64 bits.
Unknown flags, signs, fractional values, exponents and leading-zero encodings are
rejected on role writes. Bit numbers are stable and append-only; do not recycle
bits when a capability is retired.

Effective grants are the OR of `@everyone` and every explicitly assigned role.
There are no implicit grants from position and no per-role deny flags. A zero
bitfield grants nothing additional; it cannot cancel another role's grants.

`Administrator` expands to every known permission, including future known flags,
but **does not bypass hierarchy or protected-system-role rules**. An administrator
whose highest role is at position 5 cannot modify a role at positions 0–5.

Mutations require all relevant conditions:

- The operation's fine-grained permission flag.
- A target custom role strictly below the actor's highest role.
- Other accounts must be below the actor in the hierarchy. Actors can change
  their own assignments only for roles below their highest role.
- In each scope, both the existing role and the requested grants must fit
  within the actor's effective permissions in that scope.
- A move or insertion destination must stay below the actor and above @everyone.

Administrative writes re-read the session, grants and hierarchy after obtaining
the transaction lock. Decisions do not trust a cached HTTP permission snapshot.
Session tokens contain no permission claims, and there is no cross-request role
cache. Permission changes and revocations apply to existing sessions immediately
on subsequent requests.

Authentication, registration, verification, recovery and current-session logout
remain available independently of role grants. Authenticated users can always
inspect their own roles/effective permissions, even if an owner removes all
@everyone grants. Recovery still validates tokens, account status and email
verification; it is not an administrative bypass.

## Admin panel access

`admin.access` (bit 146) opens Administration and is required alongside the
permissions for each administrative action. Owner and Administrator include it.
Existing custom roles need an explicit grant, which can come from another role.
For example, a member with `roles.view` alone cannot open Roles or call `GET /roles`.

The gate covers `/panel-config/presets`, `/roles`, `/users`, `/access/audit-log`, `/vnodes`, `/vnode-locations`,
`/instances` (including consoles), `/blueprints` and `/workspaces/lookup`.
The permission catalog, personal routes and customer workspace routes keep
their own access rules.

## API

Every route below is under `/v1` and requires authentication. [API keys](auth.md#api-keys)
can use a subset of routes with explicitly selected permissions. Responses use the
standard kaomoji envelope. All IDs and permission bitfields are JSON strings.

| Method | Route | Required permission |
| --- | --- | --- |
| GET | `/permissions` | `permissions.view_catalog` |
| GET | `/me/permissions` | Authenticated account or API key |
| GET | `/me/roles` | Authenticated account |
| GET | `/roles` | `roles.view` |
| POST | `/roles` | `roles.create` |
| GET | `/roles/{id}` | `roles.view` |
| PATCH | `/roles/{id}` | `roles.update` for metadata, `roles.update_permissions` for grants; both if both change |
| DELETE | `/roles/{id}` | `roles.delete` |
| PATCH | `/roles/{id}/position` | `roles.reorder` |
| GET | `/roles/{id}/members?q=…&before=…&limit=…` | `roles.view_members` |
| GET | `/users/{user_id}/roles` | `members.view_roles` |
| GET | `/users/{user_id}/permissions` | `members.view_permissions` |
| PUT | `/users/{user_id}/roles/{role_id}` | `roles.assign` |
| DELETE | `/users/{user_id}/roles/{role_id}` | `roles.revoke` |
| GET | `/access/audit-log` | `audit_log.view` |

The optional member filter matches display names and usernames, including
`@username`. The filter runs before pagination and never searches email addresses.

Create returns 201. Assign/revoke are idempotent. Deleting a custom role also
removes its explicit assignments. Hierarchy and grant-subset checks still apply
to idempotent assignment requests.

### Create a role

```json
{
  "name": "Node Reader",
  "description": "Read-only node inventory",
  "color_hex": "7C3AED",
  "permissions": "89202980794122492567351798910208075198627840",
  "instance_permissions": "0",
  "position": 1
}
```

Both bitfields default to `"0"`. Position defaults to immediately above @everyone.
Description and color are optional. Names contain 1–100 characters, descriptions
1–5000, and colors exactly six hexadecimal characters without `#`.

### Edit or move a role

```json
{
  "name": "Updated role",
  "description": null,
  "color_hex": null,
  "permissions": "89202980794122492566142873090593446023987200"
}
```

Missing fields are unchanged. Explicit null clears optional description/color.
Use the position route to move a role:

```json
{ "position": 2 }
```

Position and system kind cannot be changed through the metadata endpoint. The
caller never submits a complete reordered list or fills in gaps manually.

### Read effective permissions

`GET /me/permissions` returns:

```json
{
  "user_id": "<snowflake>",
  "granted_permissions": "66902235595591869424607154817945084517943294",
  "effective_permissions": "66902235595591869424607154817945084517943294",
  "granted_instance_permissions": "21821617495734770783530583562386093555843072",
  "effective_instance_permissions": "21821617495734770783530583562386093555843072",
  "highest_position": 1,
  "is_owner": false,
  "roles": [
    {
      "id": "<everyone-role-snowflake>",
      "kind": "everyone",
      "position": 1,
      "permissions": "66902235595591869424607154817945084517943294",
      "instance_permissions": "21821617495734770783530583562386093555843072"
    }
  ]
}
```

The example is the `data` portion for a new installation with only the two system
roles. @everyone's position changes as custom roles are inserted. Frontends should
parse strings with `BigInt`, not `Number`, and check flags with bitwise operations:

```js
const effective = BigInt(data.effective_permissions)
const required = (1n << 146n) | (1n << 80n)
const mayViewNodes = (effective & required) === required
```

### Pagination and auditing

Role-member lists and audit lists use optional `before=<snowflake>` and `limit=1..100`
(default 50). Responses contain `members` or `events`, plus `next_cursor` when more
results remain. The @everyone member list represents its implicit memberships.

Role creation, metadata/grant edits, movement, deletion, membership assignment,
revocation, local ownership changes and inventory configuration changes are audited in the same transaction as the
change. Failed requests and idempotent no-ops do not create change events. This is
an administrative audit log; it does not claim to audit every profile/auth action.
No HTTP route edits or deletes audit records.

## Existing route checks

The default role initially grants the self-service permissions below. Removing
one enforces the restriction immediately:

| Route / field | Permission |
| --- | --- |
| GET `/me` | `profile.view` |
| PATCH `/me`, `name` | `profile.update_name` |
| PATCH `/me`, `username` | `profile.update_username` |
| POST `/me/email` | `profile.change_email` |
| PUT `/me/password` | `profile.change_password` |
| DELETE `/me` | `profile.delete`, with owner protection |
| GET `/me/sessions` | `sessions.view_own` |
| DELETE `/me/sessions/{id}` | `sessions.revoke_own` |
| DELETE `/me/sessions` | `sessions.revoke_all_own` |

A profile patch containing two fields requires both flags and never partially
applies one field. Current-session POST `/auth/logout` remains usable without a
permission grant.

### Personal API keys

`api_keys.create` (185) allows creation and use of scoped keys. It is off by
default for ordinary users. `POST /me/api-keys` also requires the current
password. With a login session, users can list and revoke their own keys
through `GET /me/api-keys` and `DELETE /me/api-keys/{id}` even after losing
the grant. A key cannot call any of these management routes.

### Panel API keys

All three routes require a login session, `admin.access` and
`panel_api_keys.view` (186). `GET /api-keys` lists active keys.
`POST /api-keys` also requires `panel_api_keys.create` (187) and the
current password. `DELETE /api-keys/{id}` also requires
`panel_api_keys.revoke` (188) and can retire any panel key.

Restrict creation to trusted operators. They can delegate supported
panel-wide permissions they hold, and those grants survive changes to
the creator's roles and account. A panel key has no user or workspace
membership. Neither type of key can manage keys or inherit Administrator.

## Catalog and future features

`GET /permissions` returns each permission's `name`, `bit`, decimal-string `value`,
description, panel default and `available` status. Only entries with
`instance_scoped: true` are valid in `instance_permissions`. The source of truth is
`src/permissions/catalog.rs`. Do not hardcode a 64-bit representation in clients.

Location/vNode administration flags are implemented, including separate endpoint,
credential-rotation and maintenance permissions. Monitoring requires `vnodes.view`
plus `vnodes.health` (87), `vnodes.report` (88), `vnodes.guest_stats` (89) or
`vnodes.networking` (90) for each respective view. A system report includes its
own health reading. Network changes require both view and networking access
plus the individual create-network (91), create-IP-pool (92), create-port-pool
(93) or reconcile (94) permission. Each type also has separate update and delete
flags for bridges (97–98), IP pools (99–100) and port pools (101–102). See [vnodes.md](vnodes.md).

## User administration

The Users page requires `admin.access` and `users.view` (40). These routes
require both grants plus the extra permissions shown below. Paths start at `/v1`.

| Method | Path | Additional grant |
| --- | --- | --- |
| GET | `/users?limit=25&before=…&q=…` | None |
| GET | `/users/{user_id}` | None |
| POST | `/users` | `users.create` (47) |
| PATCH | `/users/{user_id}` | `users.update_profile` (41) for name and username, `users.change_email` (49) for email |
| POST | `/users/{user_id}/disable` | `users.disable` (42) |
| POST | `/users/{user_id}/enable` | `users.enable` (43) |
| DELETE | `/users/{user_id}` | `users.delete` (44) |
| POST | `/users/{user_id}/send-link` | `users.send_reset` (48) |
| GET | `/users/{user_id}/sessions` | `sessions.view_any` (45) |
| DELETE | `/users/{user_id}/sessions` or `/users/{user_id}/sessions/{session_id}` | `sessions.revoke_any` (46) |

Search matches names, usernames and email addresses, including disabled accounts.
Use `next_cursor` as the next request’s `before`. The separate assignment lookup
`GET /users/lookup?q=…` requires `roles.assign` or both `instances.view` and
`instances.assign` and excludes disabled accounts. It ranks exact matches before
prefixes and other partial matches. Omit `q` for recently created accounts
(also requires `users.view`). Include `role_id` to see an `assigned` flag for
explicit role assignments (also requires `roles.view_members`).

Create with `name`, `username` and `email` to send a one-time setup link.
Adding `password` requires the recipient to verify their address before login.
The account starts with only the default role. The send-link route chooses setup,
verification or password reset from the account state. The response field
`email_queued` indicates whether the local worker accepted the message.
It is null when no email was needed. Retry a failed enqueue with send-link.

The API rechecks the hierarchy under the role lock. Account changes and session
access require a lower target whose effective grants the actor holds. Use the
existing member role routes for role changes, including lower roles on yourself.
Email changes invalidate sessions and outstanding links and require fresh
verification. Disabling also revokes all sessions and links. Re-enabling retains
existing roles.

`DELETE /users/{user_id}` permanently deletes the account by default and frees
the username and email for reuse. Pass `?soft_delete=true` to keep the account
record and reserve both. Both modes revoke sessions and links, remove roles
and workspace memberships, and unassign personal instances. Transfer or remove
owned workspaces before deleting the account.

## Panel config

`GET /v1/panel-config` publicly returns `panel_name`, `appearance`, `theme_id`,
`registration_enabled` and `show_branding`. The API initializes a Default preset named vPanel with
public registration enabled on first startup. Closing registration blocks
`POST /v1/auth/register`. Admin creation, setup, verification and recovery stay
available.

All preset operations require `admin.access` and `panel_config.view` (152).
The collection path is `/v1/panel-config/presets`. Use GET to list presets,
POST to create an inactive one (153, `panel_config.create`) and PUT on
`/{id}` to update (154, `panel_config.update`). Supply `name` (1–64 characters),
`panel_name` (1–48) and a boolean `registration_enabled`. The optional
`appearance` accepts `desktop`, `cloud` or `studio`. Omitting it defaults to
`desktop` on creation and keeps the saved value on update. Layout previews
in the web panel are local to the current tab.

POST to `/{id}/activate` switches presets atomically. Activation and changes to
the active preset require `panel_config.activate` (155). DELETE on `/{id}`
requires `panel_config.delete` (156) and an inactive preset.

### Email and frontend

`GET /v1/panel-config/settings` requires `admin.access` and `panel_config.view`.
It returns `show_branding`, `frontend_url`, `email_from_name`, `email_from_address`, `mail_provider`,
`smtp` (or null), `resend_configured`, `smtp_password_configured` and a decimal
string `revision`. Both credentials are write-only.

PATCH the same route with the last `revision` and the fields to change. Every
field in the request requires its own permission in addition to the two above.

| Fields | Additional permission | Bit |
| --- | --- | --- |
| `show_branding` (defaults to true across all presets) | `panel_config.update` and `panel_config.activate` | 154 and 155 |
| `email_from_address`, `email_from_name` | `panel_config.email` | 157 |
| `resend_api_key` | `panel_config.resend_key` | 158 |
| `frontend_url` | `panel_config.frontend_url` | 159 |
| `smtp`, `smtp_password`, `clear_smtp` and the connection check | `panel_config.smtp` | 174 |
| `mail_provider` (`resend`, `smtp` or `disabled`) | `panel_config.mail_provider` | 175 |

Save a server with a complete `smtp` object containing `host`, numeric `port`,
`security` (`starttls` or `tls`) and `username`. Send `smtp_password` alongside
the object when setting a login or changing its connection details. An empty
username clears authentication. An unchanged login retains its password when
the password field is omitted. Editing an active SMTP server takes effect on
the next email. Anyone who can edit it can redirect password reset emails.

POST `/v1/panel-config/settings/smtp/check` with the saved `revision` to check
the connection, including authentication if configured, without sending mail.
Each admin has five checks per minute. Selecting a delivery provider requires
saved credentials or a configured relay. Selecting `disabled` pauses outgoing
email and keeps both providers' settings.

Set `clear_smtp` to true to delete the saved SMTP connection and password.
Omit `smtp` and `smtp_password` in this request. When SMTP is active, also set
`mail_provider` to `resend` or `disabled`. The API checks both permissions and
commits the switch and removal together.

Omitted fields stay unchanged. A stale revision returns 409. An unauthorized
field rejects the entire update. Audit entries list the changed field names only.
These settings apply across presets. Grant URL access carefully because it
controls both the trusted browser origin and the destination of password resets.

### Custom themes

The [theme library](themes.md) requires `admin.access`, `panel_config.view` and
`themes.view` (168). Viewing includes authenticated previews and thumbnails.

| Action | Additional permission | Bit |
| --- | --- | --- |
| Import a package | `themes.import` | 169 |
| Export the original file | `themes.export` | 170 |
| Assign, remove or publish a custom theme | `themes.apply` | 171 |
| Delete an unused theme | `themes.delete` | 172 |
| Replace an unused theme | `themes.update` | 173 |

Creating, opening a local file, previewing a draft and building a new package
use `themes.import`. Opening a library theme for editing also requires
`themes.export`. Replacement requires all three of import, export and update.

Preset permissions still apply. Activating a different preset requires
`themes.apply` and `themes.view` if either preset uses a custom theme.
**Show in Preferences** requires `themes.apply` and `panel_config.activate`
in addition to library access. It publishes the theme's CSS and bundled
assets, as does using it in the active preset. Hiding a theme clears its
personal selections without detaching it from presets.

Signed-in users with `profile.view` can choose built-in layouts and published
themes for their own account. This gives no access to the admin library,
drafts or package downloads.

## Code layout

- `permissions.rs` and `permissions/` define bitfields, the permission catalog and role kinds.
- `services/access.rs` and `services/access/actor.rs` handle access and hierarchy checks.
- `services/roles.rs` owns role operations. Bootstrap and membership live in `services/roles/`.
- `db/roles.rs` and `db/roles/` hold role queries, the access lock and membership queries.
- `services/audit.rs` filters records from `db/audit.rs` for the current viewer.
- `extractors/permissions.rs` defines `Member` and `Require<{ Permission::Flag as u16 }>`.
- `routes/roles.rs` maps endpoints to HTTP handlers in `handlers/roles.rs`.

Register administrative routes in the feature's `admin_routes` function and use the appropriate
permission extractor for each action. Mutations
that depend on mutable role/member hierarchy must re-authorize under the shared
access transaction lock, following `AccessService::begin_admin_transaction`.

## Instances

Bits 112–143 and 176–184 identify [instance actions](instances.md). The same action uses
the same bit in both scopes. Each scope requires its own `instances.view` (112).
The [suspension actions](instances.md#suspension) are admin-only.
`instances.suspend` (176) includes a graceful shutdown request, while
`instances.unsuspend` (177) restores access without starting the instance.
`instances.force_stop` (178) allows an immediate power cut in either scope.
Grant it separately from `instances.stop` (118). It is excluded from the
initial customer defaults.

Backup grants are opt-in. Grant `instances.backups_view` (179) for all
backup actions. Creating (180) and downloading (181) also require file read
access. Restoring (182) requires both file read and write access. Deletion
(183) frees the slot. Only admins with `instances.backup_slots` (184) and
backup visibility can configure slots, storage engines and size limits.
Backups can contain historical data. Check them before reassigning an instance.

For example, to allow a customer to reinstall their own instances, grant
`instances.reinstall` (122) in **Own & shared**. View can come from another
role, including @everyone. Leave **All instances** unchecked. On a shared
instance, a member also needs the workspace grant or an instance override.
Reinstall runs code as guest root. Installer output (121), reinstall and
deletion (116) are excluded from the initial customer defaults.

`granted_instance_permissions` combines the raw grants from all roles.
`effective_instance_permissions` applies Administrator and the required view
permissions. For the actual actions on a specific machine, use `permissions`
from its `/me/instances` response, which also accounts for workspace access.

In **All instances**, the same reinstall grant applies to every guest through
the admin routes with `admin.access` and admin `instances.view`. Assignments,
host resources and port changes are admin-only. Anyone able to reassign a
guest can grant themselves guest root.

## Blueprints

Bits 160–165 control [the package library](instances.md#library). Reading a
package, saving a new file, downloading the archive, using it for provisioning
and deleting it have separate grants. Using a saved package also requires
the same instance permissions as a direct upload.

The [package editor](instances.md#package-editor) requires view and upload.
Editing a stored copy also requires download access. Grant `blueprints.update`
(165) to allow replacing the original under its existing ID.

## Workspaces

The default role includes `workspaces.create` (144) and `workspaces.join` (145).
These control creation and invitation acceptance. Existing membership and
[workspace permissions](workspaces.md) are scoped to each workspace separately.
Granting a member guest access never changes their platform role.
