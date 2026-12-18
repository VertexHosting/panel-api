# Instance management

vPanel gives each instance a snowflake ID and stores the pair of vNode ID and
remote instance ID. Use the panel ID as a decimal string in panel URLs. All
routes below start with `/v1` and require a panel session. The node credential
stays on the API server. Administrative routes also require `admin.access`.
Customer routes under `/me/instances` require [Own & shared](permissions.md#instances)
visibility and the action grant. Workspace members also need access on that guest.

## Inventory and access

Admin responses include `admin.owner_name` for personal assignments and
`admin.can_view_workspace` for the signed-in administrator. The latter indicates
whether that account can open the same instance under `/me/instances/{id}`.
Switching views keeps the same session and uses the destination's permissions.

| Route | Required access |
| --- | --- |
| GET /instances | instances.view |
| GET /instances/{id} | instances.view |
| POST /vnodes/{node}/instances | instances.view, vnodes.view, instances.create |
| POST /vnodes/{node}/instances/import | instances.view, vnodes.view, instances.import |
| POST /blueprints/inspect | instances.view, instances.reinstall |
| PUT /instances/{id} | instances.view, instances.assign |
| PUT /instances/{id}/name | instances.view, instances.rename |
| DELETE /instances/{id} | instances.view, instances.delete |
| DELETE /instances/{id}/registration | instances.view, instances.forget |
| GET /me/instances or /me/instances/{id} | Personal owner, workspace owner or member with instance visibility |
| PUT /me/instances/{id} | Personal or workspace owner moving between their own destinations |
| PUT /me/instances/{id}/name | View and rename |
| DELETE /me/instances/{id} | View and delete |
| POST /me/instances/{id}/blueprints/inspect | View and reinstall to preview an uploaded package |

List pages hold 100 entries. Pass the returned `next_cursor` as `before`.
Admins can filter by `vnode_id`. For import, take the remote ID from
`GET /vnodes/{node}/instances/stats` and send `{"remote_id":"…","name":"api-01"}`.
Import reads details without changing Incus.
Unregister only after the remote status endpoint returns 404. Stop a guest
before deleting. A vNode registration cannot be deleted while it has guests.

Use `GET /users/lookup?q=…` to find an active user by name, username or email.
PUT `{"owner_id":"123"}` to assign a verified account, `{"workspace_id":"456"}`
to assign a [workspace](workspaces.md), or `{"owner_id":""}` to revoke.
Only one destination can be active. Treat assignment rights as equivalent to
root on every guest. Reassigning does not remove existing SSH keys, processes
or files. Rebuild or sanitize a guest before transferring it between customers.

## Display names

Send `{"name":"api-02"}` to either rename route. Creation, import and rename
use the same rules. Names must have 1–100 characters after trimming and cannot
contain control characters. Duplicates are allowed. Use the panel ID for lookups.

vPanel stores one name shared by everyone with access. A rename leaves the
hostname, Incus name, IDs and running processes alone. It works without a live
connection to vNode. Each change records `old_name` and `new_name` in the
`instance.renamed` audit event.

## Create

```json
{
    "name": "example",
    "kind": "container",
    "image": "debian/13",
    "cpu": 2,
    "memory_mib": 2048,
    "disk_mib": 10240,
    "start": true,
    "networking": {
        "interfaces": [
            {"name": "eth0", "network": "tenantbr0", "ipv6": {"pool": "guest-v6"}}
        ]
    }
}
```

Choose `container` or `virtual-machine`. Images come from images.linuxcontainers.org.
Optional fields include `description`, `architecture`, and resolved blueprint
`provisioning` (requires instances.reinstall). Supply an IPv4 pool in `ipv4`
alongside `ipv6` for dual stack. Explicit interfaces and forwards require their
respective grants. Use `{"automatic":true}` for vNode's private IPv4 bridge
or `{}` for an isolated guest. The panel constructs the root disk and limits.

A 202 response includes the registered panel ID. Poll status until ready or
failed, then check provisioning separately. After a timeout check the inventory
on both sides before retrying. An accepted but unregistered guest can be imported.

## Vertex Blueprint Packages

A Vertex Blueprint Package (`.vbp`) is a ZIP archive with a `Blueprint.toml`
manifest. It can define an application, an installer and bundled assets, input
variables, suggested resources and listening ports.

### Library

In **Administration → Blueprints**, upload a file or select a saved package to
view its details. Each upload gets a new snowflake ID, even when the identifier
and version match another upload. vPanel validates the archive and stores the
complete original file as PostgreSQL `BYTEA`. The library limit is **10 MB**
(10,000,000 bytes) per package, excluding multipart overhead. The parser also
limits expanded data to 24 MiB, individual entries to 8 MiB and the manifest
to 64 KiB. No installer runs during upload or preview.

These routes require `admin.access` and `blueprints.view` (160). All paths are
under `/v1`.

| Method | Path | Additional grant | Result |
| --- | --- | --- | --- |
| GET | `/blueprints` | None | Summaries and `next_cursor`. Use `q`, `before` and `limit` to search or paginate |
| POST | `/blueprints` | `blueprints.upload` (161) | Send one multipart file named `blueprint`. Returns the saved summary with ID and SHA-256 |
| GET | `/blueprints/{id}` | None | Preview including manifest defaults |
| GET | `/blueprints/{id}/download` | `blueprints.download` (162) | Original bytes as a file attachment |
| DELETE | `/blueprints/{id}` | `blueprints.delete` (164) | Removes only this copy. Installed instances keep their current files |

Keep secrets out of shared packages. Supply deployment values when using the
package. The library stores no overrides from instance creation or reinstall.

### Package editor

Choose **Open package editor** to start a new package or open a local `.vbp`.
Use the pencil on a library entry to edit that copy. The form rewrites TOML
when you change a manifest field. Use the **Blueprint.toml** tab to keep
existing comments and formatting. Drafts live in the current tab.

The editor requires `admin.access`, `blueprints.view` and `blueprints.upload`.
Opening a stored package also requires `blueprints.download`.

| Method | Path | Input and result |
| --- | --- | --- |
| POST | `/blueprints/editor/open` | Multipart file named `blueprint` (up to 32 MiB). Returns the filename, original manifest text, base64 files by path and a null SHA-256 |
| GET | `/blueprints/{id}/editor` | Same document with the stored SHA-256 |
| POST | `/blueprints/editor/build` | One multipart field per file, named by relative path including `Blueprint.toml`. Returns a validated `.vbp` without saving or executing its contents |
| PUT | `/blueprints/{id}?expected_sha256=…` | Multipart file named `blueprint` (up to 10 MB). Requires download and `blueprints.update` (165). Replaces the archive under the same ID |

**Save as copy** uses the library upload route and creates a new ID.
**Replace original** asks for the original filename. It affects future
deployments only. Send the checksum from when you opened the document.
A changed archive returns HTTP 409 so you can review it before trying again.

### Using a package

Choose a saved package or a local file in **Create instance** or **Provisioning → Reinstall**.
Using a stored copy requires `blueprints.view` and `blueprints.use` (163)
alongside the existing instance permissions. The vNode receives resolved
instructions. It does not need database access.
The create form fills in the suggested image, type, architecture and limits.
Check those values and the network selection before submitting. For each
listener the panel suggests a free port on a compatible pool, preferring IPv6.
Enable **Assign on creation** for each forward you want. The API checks
selected pool ports again before sending the creation request. vNode makes
the final allocation. Reinstall keeps the existing forwards.

For example, to forward TCP port 25000 to an API listening on guest port 8080,
include this in `networking` when `shared-tcp` is on the automatic IPv4 bridge.

```json
{
  "automatic": true,
  "ports": [
    { "name": "http", "interface": "eth0", "pool": "shared-tcp",
      "protocol": "tcp", "public_port": 25000, "guest_port": 8080 }
  ]
}
```

For one-time uploads, send a `.vbp` file in the multipart field `blueprint`.
For a saved package, send its snowflake as the plain text field `blueprint_id`
instead. To pin the reviewed contents, include the preview's SHA-256 as the
text field `blueprint_sha256`. A mismatch returns HTTP 409.
Create and reinstall accept exactly one source per multipart request.
Send other text fields as JSON.

| Route | Other fields |
| --- | --- |
| POST /blueprints/inspect | None. Returns metadata, environment, requirements, listeners, variable definitions and menu summaries |
| POST /vnodes/{node}/instances | `instance` with the create settings above and optional `variables` |
| POST /instances/{id}/reinstall | Optional `variables`. Reuses the existing guest and its resources |

Use string values in the `variables` object, for example
`{"MEMORY_MIB":"2048","ENABLE_METRICS":"false"}`. Omit read-only variables.
The API converts inputs to the declared types, applies defaults and validates
choices and ranges. One-time inspection keeps no package on the server.
Include the file again when creating or reinstalling.

For one-time uploads, vPanel reads up to 32 MiB of ZIP data in memory using the Vertex Blueprint
library. It sends vNode the resolved `provisioning` object, including embedded
assets. The resolved instructions must fit in 12 MiB. Existing JSON requests
still work. An empty reinstall request reuses the saved instructions.

Installing requires `instances.reinstall` in addition to the base route
permissions. Only use packages you trust. Provisioning starts the guest,
and installers run as root inside it. Inspecting the file runs no scripts.

### Menu defaults

Each `[[menus]]` entry in `Blueprint.toml` defines an instance or application menu.
Package previews show each menu's name, scope, item count and whether it contains scripts.
See the [example package](https://github.com/VertexHosting/blueprint/tree/main/examples/Menus)
for both scopes.

Creating an instance requires `instances.menus_manage` for instance menus and
`instances.app_menus_manage` for application menus. Any item with a script also
requires `instances.exec`. vPanel checks these permissions before requesting the guest.

vPanel saves the menus and their items in declaration order in the same database
transaction as the instance. It copies the contents of each referenced script into
its item. Menu scripts stay out of the provisioning request. Reinstalling keeps
existing menus unless you opt in to replacement with a package.

### Import menus into an existing instance

Use the admin or personal instance path as the base for these requests. You need
manage permission for every menu scope in the package, plus `instances.exec`
if the import adds or removes scripts. Only menus in the included scopes are
replaced. Application menus target the blueprint's managed application. Other
applications keep their menus, even if one of them is the primary application.

1. Inspect a file with `POST /menus/import/inspect` (multipart field `blueprint`)
   or read the saved blueprint preview. Review the names and scopes.
2. Call `GET /menus/import?instance=true&application=false`, setting both flags
   to match the package. The response includes `revision`, `existing` and
   `has_scripts`. Ask for confirmation if `existing` is greater than zero.
3. Send the package or saved package reference with the multipart field
   `replace_menus` containing `{"revision":"<revision>","confirmed":true}`.
   If the assignment or affected menus have changed, review a fresh preview.

Use `POST /menus/import` to replace menus immediately in one transaction. This
leaves guest files alone and skips the installer. The blueprint app must already
exist for application menus. The response includes `application_id` for opening
an application-only import, otherwise it is null.

Use `POST /reinstall` with the same field to wait for a successful install.
The response and `GET /provisioning` report `menu_import` as `pending`, `applied`
or `skipped`. vPanel checks the installation attempt, session, permissions,
assignment and menu revision again before replacing menus. Failed or superseded
installs and jobs still pending after 24 hours leave the existing menus in place.

## Using and editing menus

Start with `/instances/{id}/menus` for administration or `/me/instances/{id}/menus`
for personal and workspace instances. Add `?application_id={app}` when listing
or creating menus for a particular app. All subsequent requests use the scope
stored on the menu. Menu and item IDs are decimal strings.

| Method and suffix | Result |
| --- | --- |
| GET / | List menus in display order |
| GET /applications | List application IDs and names for the target picker |
| POST / | Create a menu with `name` and optional `description` |
| GET /{menu} | Get the menu and its ordered items, excluding script source |
| PUT or DELETE /{menu} | Change the name and description or remove the entire menu |
| PUT /{menu}/position | Move within this scope with `{"position":0}` for first place |
| POST /{menu}/items | Append an item. Use the manifest fields with the script text in `script` |
| PUT or DELETE /{menu}/items/{item} | Replace the item definition or remove it |
| PUT /{menu}/items/{item}/position | Move within the menu using a zero-based position |
| GET /{menu}/items/{item}/script | Read the source text separately |
| POST /{menu}/values | Run getters for this menu. Returns one `{id, value, error}` per reading |
| POST /{menu}/items/{item}/execute | Change a value or run a button |

Instance menus have separate `instances.menus_use` and `instances.menus_manage`
permissions. Application menus use `instances.app_menus_use` and
`instances.app_menus_manage`. Either permission allows viewing the layout.
Use is required to run scripts, including getters. Manage is required to edit.
Reading, creating, changing or deleting script source also requires `instances.exec`.

For execution, include the item's original `updated_at` string. Pass a typed
`value` for a setting and omit it for a button. Send `confirmed: true` after
the user confirms when `confirm` is enabled. A stale timestamp returns 409.
Refresh and review the item before trying again. After a successful write the
API reads the saved value. If that read fails, refresh before repeating the write.

### Script contract

Use a vNode build with exec stdin and timeout support. The guest needs
`/bin/sh` and `timeout` with `-k` support. Each invocation runs as **guest root**.
Instance scripts start in `/`. Application scripts start in the current app
working directory with `VPANEL_APPLICATION_ID` set. The directory is only a
starting location. Review every script before granting access to its menu.

Each scripted item has one shell script. The first argument is `get`, `set`
or `run`. For `set`, the second argument holds the validated value. Quote
`"$2"` when using it. Keep credentials out of command arguments and output.
Scripts arrive on stdin, so avoid reading stdin inside the script.

| Item type | Script behavior |
| --- | --- |
| `label`, `separator` | Static content without scripts |
| `button` | Handle `run` on an explicit request. Never included in a getter batch |
| `readonly`, `badge` | Print text on `get` |
| `progress` | Print a number from 0 to 100 on `get` |
| `bool` | Print true or false on `get`. Persist true or false on `set` |
| `input_int`, `slider` | Read and write integers. Use `options.min`, `options.max` and `options.step`. Sliders default to 0–100 in steps of 1 |
| `select` | Read and write one of the strings in `options.choices` |
| `input_str` | Read and write text up to 4,096 bytes |

Getters should have no side effects. Print just the value on stdout.
The panel removes one final newline. Exit zero on success and return a nonzero
code on failure. A failed getter leaves other controls usable.

## Guest routes

Append these suffixes to `/instances/{id}` for administration. All admin
operations require `instances.view` plus the indicated `instances.*` grant.
The Workspace column shows which operations support customer grants at
`/me/instances/{id}` while the node is outside maintenance. Advanced is a browser display preference.
Turning it off leaves guest access unchanged.

| Method and suffix | Grant | Workspace |
| --- | --- | --- |
| GET /status, GET /stats | view, stats respectively | Yes |
| GET /details, PATCH /resources | details, resources respectively | No |
| POST /start, /stop | start, stop respectively | Yes |
| POST /restart | start and stop | Yes |
| GET /provisioning, POST /reinstall | provisioning, reinstall respectively | Yes |
| POST /exec | exec | Yes |
| WS /terminal, /logs | terminal, logs respectively | Yes |
| GET /agent | agent_view | Yes |
| DELETE /agent, POST /agent/{install,repair,update} | agent_manage | Yes |
| GET /applications or /applications/{app} | apps_view | Yes |
| POST /applications, PUT or DELETE /applications/{app} | apps_manage | Yes |
| POST /applications/{app}/{start,stop,restart,kill} | apps_power | Yes |
| WS /applications/{app}/console | apps_console | Yes |
| GET /files, /files/text, /files/download | files_read | Yes |
| POST /files, PUT /files/text, /files/upload | files_write | Yes |
| GET /networking | networking | Yes |
| POST /networking/interfaces, DELETE /networking/interfaces/{name} | interfaces | No |
| POST /networking/ports, DELETE /networking/ports/{name} | ports | No |

Assigning and releasing ports, including at creation, also requires
`vnodes.view`, `vnodes.networking` and `instances.networking`. Customers with
network visibility can copy their own assigned addresses. See [allocations](vnodes.md#allocations).

**Display names** can be changed through `PUT /instances/{id}/allocation-name`
with `{"name":"web","display_name":"Website"}`. This requires the same admin
grants as assigning ports. An empty display name restores the original name.
The label applies to the whole named forward. It leaves vNode identifiers,
application variables and active connections unchanged. Releasing and reusing
a port creates a new device that does not inherit the previous label.

**Primary application** is shared across the instance. Use
`PUT /instances/{id}/primary-application` or `PUT /me/instances/{id}/primary-application`
with `{"application_id":"<vNode application ID>"}`. This requires application
view and management permissions in the corresponding scope. The applications
list marks the saved selection with `primary: true`. Overview shows the only
app automatically, or the selected primary when several exist. The console
still requires the application console grant. Choosing a primary does not
change the running processes.

Power requests continue on the API server if the browser disconnects.
Restart waits for vNode to confirm shutdown before requesting startup.
The API rechecks access before each step. If startup fails, check the guest's
power state before trying again.

Use vNode JSON bodies and file query parameters. Empty successful operations
return a vPanel JSON confirmation. Upload raw bytes. Download binary data.
For streamed file jobs require a final complete NDJSON record. WebSockets use
the same origin policy and session cookie as the panel. Forward HTTP upgrades
and disable buffering for streaming responses in reverse proxies. Terminal
bytes and log output are binary. Use text JSON for resize and application frames.
Open sockets recheck session and access every five seconds. Audit events record
requested changes and connections without command text, file data or secrets.
