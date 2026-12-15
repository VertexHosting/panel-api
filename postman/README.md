# vPanel Postman files

- Import `vPanel.postman_collection.json`.
- Optionally import `vPanel Local.postman_environment.json` and select **vPanel · Local**.
- Set `email`, `password`, `username` and `name` in that environment. Without an
  environment, use the collection's Variables tab instead.
- `base_url` defaults to `http://127.0.0.1:22016`, without `/v1` at the end.

Folders 19–21 cover instance administration and guest controls. Set
`instance_id` to the panel snowflake from create, import or list. Import takes
`remote_instance_id` from the vNode stats inventory. Use the assigned customer's
session for folder 21. Set `application_id` from the application list. These
requests change real guests, including deletion. See [instance management](../docs/instances.md)
for WebSockets and permissions.

For `.vbp` uploads in folder 19, choose the package in the `blueprint` file
field for each request. Inspect first, then set the `variables` JSON text
field and review the `instance` settings for creation. Reinstall changes the
selected guest in place. Both actions can run guest root scripts. Folders
20 and 21 include restart for admin and customer sessions.

Folder 22 covers [workspaces](../docs/workspaces.md). Use folder 06 to sign in
a second verified account and capture `member_token` and `member_user_id`.
Copy the ID from **Create workspace** into `workspace_id`. Set
`workspace_identifier` to the second account's username or email. After inviting,
copy the ID from **Member · Incoming invitations** into `invitation_id` and
choose accept or decline. Requests marked **Member** use the second session.

The example `workspace_permissions` grants visibility and metrics.
The override denies metrics for `instance_id`. Set both `workspace_allowed`
and `workspace_denied` to `0` to inherit all workspace grants again.
Moving an instance changes who has access to that guest.

## First login

1. Start the API and send **Register primary account** with your chosen credentials.
2. Copy the emailed token or complete link into `verification_token`.
3. Send **Verify email**.
4. Send **Login — saves primary token**.

Login saves `access_token` and `current_session_id`. Most authenticated requests
inherit the primary bearer automatically. Get my profile also captures `user_id`.
No database passwords, API keys, real passwords or session tokens are included in
these exports.

To use administrative requests, bootstrap your verified account locally:

```sh
cargo run -p vpanel-api -- --bootstrap-owner your-email@example.com
```

This immediately updates permissions for your existing session.

## Roles and hierarchy

**List roles** captures `owner_role_id`, `everyone_role_id` and the current
`everyone_permissions`. **Create role** captures `role_id`. Its default example
is a custom role granting `roles.view` (`"65536"`), inserted above @everyone.
All administrative routes also require `admin.access` (bit 146). Grant both
using `"89202980794122492566142873090593446023987200"` to allow listing roles.

For assignments, use another lower account as `target_user_id` or assign yourself
a role below your highest role. Folder 06 includes second-account registration/login
and a profile request that captures `member_user_id` and fills an empty
`target_user_id`. Use Verify email with the second account's link before logging
it in. Secondary requests use `member_token` without replacing the primary token.

`role_position` is an integer; lower numbers mean higher hierarchy. Owner is fixed
at 0. Custom roles must stay below your highest role and above @everyone.
Permission masks and IDs stay strings so values above JavaScript's safe-number
range are preserved. Use the permission catalog for flag values; flags marked
`available: false` describe future routes.

## Sessions and recovery

**Login again — keep primary, save second session** creates another session of the
same primary account and saves `second_access_token`, `second_session_id` and
`session_id`. Revoke selected session uses `session_id`. Session listing only
chooses a non-current session automatically, and only if `session_id` is empty.

Use `password_reset_token` for reset emails and `email_change_token` for email
change confirmations. Each accepts the token or full emailed URL. Set
`new_password` / `new_email` before the corresponding requests.

Successful password resets/changes and email confirmations update the relevant
primary credential variable and clear the revoked primary/second-session tokens.
Log in again afterward. Current logout and logout-all clear the corresponding
stored session variables. A consumed email token is cleared after success.

## Running requests

This is a manual request workbench. Verification needs an emailed token, and
logout/recovery/deletion intentionally change state. Run individual requests in
the order appropriate to your scenario rather than running every folder blindly.
Email requests send real email to the addresses you configure.

Role deletion, @everyone grant changes and account deletion are in folder 10.
Owner account deletion has its own expected-403 example in folder 11. The normal
account-deletion request expects a non-owner account.

Member lists and audit lists include first/next-page requests. First-page requests
capture `members_cursor` / `audit_cursor`; next-page requests require a nonempty
cursor. `page_size` defaults to 50, maximum 100.

## Scripts and variables

Scripts check the standard kaomoji response envelope, HTTP/body status agreement,
expected status and no-store headers. Relevant requests capture returned IDs and
tokens. Captures update collection variables and matching active-environment
variables so an empty environment token cannot shadow a newly captured token.
See [Postman's variable scope reference](https://learning.postman.com/docs/tests-and-scripts/write-scripts/postman-sandbox-reference/pm-variables/).

Body placeholders such as `{{json_password}}` are request-local JSON literals
computed from the ordinary `password` variable. They deliberately have no extra
quotes around them in raw JSON. This preserves quotes/backslashes in passwords,
keeps numeric positions numeric, and avoids changing the request body from a
script. Edit the ordinary variables, not the generated `json_*` helpers.

Both files start with blank credentials. After using them, exporting the
collection/environment can include captured credentials; keep those exports
private.

Validated locally: route coverage against both Rust routers, JSON file structure,
JavaScript syntax for every script, all body expansions, special-character
password escaping, full-email-link token extraction and blank credential exports.
The files were not imported into a running Postman app or sent against the API.

## vNode inventory

Folders 12–15 cover location creation, vNode registration, metadata updates,
filtering, credential/endpoint changes, encryption rewrap, maintenance and cleanup.
Set `vnode_api_token` before registering a node; it is deliberately blank and marked
secret in the environment. The backend never returns it. Endpoint/token changes
use `new_vnode_endpoint` and `new_vnode_api_token`. These values are also private.

Create location captures `location_id`; register vNode captures `vnode_id`.
Relocation uses a manually selected `target_location_id`. Delete the vNode before
deleting its location, or the location delete will return 409. List cursors use
`locations_cursor` and `vnodes_cursor`.

Never put the server's `ENCRYPTION_KEYS` master keyring in Postman. Rewrap uses the
server's active encryption key and takes no plaintext token. See
[../docs/vnodes.md](../docs/vnodes.md) for key-rotation steps.

Folders 23 and 24 cover [panel config and user administration](../docs/permissions.md#user-administration).
Set `preset_id` from the preset list or create response. The example preset
closes public registration on activation. For an account, set `managed_name`,
`managed_username` and `managed_email`, then choose either creation request.
Email setup accepts the full link in `setup_token` and a password in
`new_password`. Manual creation uses `initial_password` and sends a verification
email. Use `target_user_id` for management and the role requests in folder 06.
Set `managed_session_id` from that account’s session list. Run individual
requests deliberately. These changes affect real accounts and public settings.

Folder 25 covers the [blueprint library](../docs/instances.md#library). Choose a
file up to 10 MB in **Save .vbp package** and copy the returned ID into
`blueprint_id`. Set `blueprint_sha256` to the checksum of the reviewed package
to pin it for creation or reinstall.

Folder 26 covers the [package editor](../docs/instances.md#package-editor).
For **Build package**, attach the manifest and add each bundled file using
its relative path as the field name. Save the response as a `.vbp` and use
folder 25 to create a copy. **Replace original** overwrites the selected
library entry and requires the original `blueprint_sha256`.

Folder 27 reads the Help catalog for the current session. Administrative
articles are included only for accounts with `admin.access`.
