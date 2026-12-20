# Frontend extensions

A `.vpx` is a ZIP with `manifest.json` and a static site under `dist/`. The manifest declares pages, workspace links, instance actions and overview cards. The panel renders those pages in a sandboxed frame. A separate service can provide billing or other application logic. A static package works without one.

## Create or edit a package

Open **Administration → Extensions → Open extension editor** for a working starter or choose **… → Edit package** on an installation. All editor endpoints require an admin session with `extensions.view` and `extensions.install`.

| Endpoint under `/v1` | Input | Result |
| --- | --- | --- |
| `GET /extensions/{id}/editor` | Installation ID | Manifest, base64 files, revision and enabled state |
| `POST /extensions/editor/open` | Raw `.vpx` | The same document without an installation revision |
| `POST /extensions/editor/build` | Multipart file parts named `manifest.json`, `dist/index.html`, etc. | Validated `.vpx` bytes |
| `POST /extensions/editor/preview` | Raw `.vpx` | Temporary `base_url` on the configured extension host |

Build checks the archive with the installation parser. Draft previews share PostgreSQL across replicas. Each session gets one active preview for up to 10 minutes. Starting another invalidates the previous one and cleans expired files. A preview uses the isolated frame with no extension backend connection. Treat its temporary URL as private.

Install and replacement use the usual extension routes. Copies require a distinct manifest ID. Replacement requires the original revision, preserves the installation settings and disables the package for review.

## Run the Billing example locally

1. Start the updated API. Startup applies the migration. Use `localhost` for the panel and its API and `127.0.0.1` for the isolated asset host.
2. From the frontend checkout, run `npm run pack:extension` and then `npm run dev`. The separate `dev:extensions` command is for previews and overrides the installed registry.
3. Sign in at [localhost:3000](http://localhost:3000). Open **Administration → Extensions → Set up hosting** and save `http://127.0.0.1:22018`. Choose **Install extension** and select `target/extensions/vertex.billing-0.1.0.vpx`.
4. Expand **Package contents** to check the two pages and three placements. Turn on Billing, choose **Add myself**, then **Save and enable**.
5. Switch to **Workspace** and open **Billing → View invoices**. The example uses fictional data. On an active instance, the same package adds a **Manage billing** link and an overview card.

### Alternative installation from the command line

After setting up hosting, you can install and enable the sample with Bash, curl and jq. Paste the **session token** from a local API sign-in at the hidden prompt. Personal and panel API keys are rejected. Keep the token out of your history and turn off shell tracing.

```bash
base=http://localhost:22016/v1
read -rsp 'vPanel session token: ' token
printf '\n'
vpanel_request() {
    printf 'Authorization: Bearer %s\n' "$token" | curl -fsS -H @- "$@"
}
result=$(vpanel_request -H 'Content-Type: application/octet-stream' \
   --data-binary @target/extensions/vertex.billing-0.1.0.vpx "$base/extensions")
id=$(jq -er '.data.id' <<<"$result")
revision=$(jq -er '.data.revision' <<<"$result")
me=$(vpanel_request "$base/me" | jq -er '.data.id')

vpanel_request -X PUT "$base/extensions/$id/settings" \
  -H "If-Match: \"$revision\"" -H 'Content-Type: application/json' \
  -d "$(jq -nc --arg user "$me" '{enabled:true,all_users:false,user_ids:[$user]}')"
unset token
```

## Deploy the asset host

Choose a dedicated HTTPS hostname separate from the frontend, API and billing backend. Keep the listener private. For example, Caddy on the same machine can use the default listener.

```caddyfile
extensions.example.net {
    reverse_proxy 127.0.0.1:22018
}
```

Save `https://extensions.example.net` in **Administration → Extensions → Set up hosting**. PostgreSQL stores it in `panel_settings.extension_origin`. If you used the earlier `EXTENSION_ORIGIN` environment variable, enter its value here once after upgrading all replicas. The API ignores the old variable.

Only the private bind address is local to each process. Override `EXTENSION_HOST` for a different IP and port, or use `EXTENSION_HOST=off` for API replicas that never receive asset traffic. At least one asset listener must be reachable through your proxy. Origin changes take effect on the next request without a restart. Clearing the origin pauses hosting and preserves enabled flags, packages, backends and user access settings. Saving an origin again resumes enabled extensions.

Preserve the public Host header. Disable caching and omit asset request paths from proxy and CDN logs. URLs contain a temporary capability that reads files for one package. Don't share those URLs. A frame URL lasts up to one hour and stops working on session revocation or extension edits. Reload the page if you need to load more assets after it expires. Without an asset origin the runtime registry stays empty. You can still install, inspect, disable and remove packages.

Keep secrets out of the ZIP. Review packages before enabling them. The iframe uses [sandboxing with scripts and an opaque origin](https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/sandbox) and a restrictive content security policy. Installed code can still see what users type into it and the instance context the panel shares. Disabling an extension revokes pending credentials and removes its UI on registry refresh. It cannot recall data already delivered or revoke sessions issued by another service.

## Manage installations

All routes below use the `/v1` prefix, an interactive session, `admin.access` and `extensions.view`. The numeric installation ID and revision are decimal strings. The manifest ID is a stable slug such as `vertex.billing`. For every change to an existing installation, send the latest revision in a quoted `If-Match` header. A stale revision returns 409. Refresh the list before retrying.

| Method and route | Additional permission | Effect |
| --- | --- | --- |
| GET /extensions | — | List manifests, revisions, SHA-256, audience and backend status. Only admins with `users.view` get names and usernames in `members`. |
| GET /extensions/host | — | Return the configured asset origin or null and the panel settings revision. This does not probe DNS or proxy connectivity. |
| PUT /extensions/host | extensions.host | Send `{"origin":"https://extensions.example.net"}` or `{"origin":null}` to pause. Use the revision from GET /extensions/host for If-Match. |
| POST /extensions | extensions.install | Send the raw ZIP body. Install disabled with an empty audience. Duplicate slugs return 409. |
| GET /extensions/{id}/download | extensions.install | Download the original ZIP. |
| PUT /extensions/{id} | extensions.install, also extensions.manage if enabled | Replace with the same slug, retain settings and disable until reviewed. |
| PUT /extensions/{id}/settings | extensions.manage | Set enabled, all_users, user_ids and optionally api_url. |
| POST /extensions/{id}/secret | extensions.secrets | Generate or rotate a backend secret. Copy it immediately from data.secret. |
| DELETE /extensions/{id} | extensions.delete | Remove the installation, assets, grants, secret and tickets. |

Settings require `enabled`, `all_users` and `user_ids`. Select everyone with `"all_users": true, "user_ids": []`. Otherwise supply unique account IDs as strings. An empty allowlist gives nobody access, including admins. Omit `api_url` to retain it or send null to clear it and invalidate its secret. The backend origin is administrator-controlled and cannot be set by an uploaded manifest.

For the account picker, an extension manager with `users.view` can use `GET /users/lookup` without permission to assign roles or instances. Managers without directory access can still add themselves and preserve existing grants.

Grant `extensions.host` only to administrators trusted to control the site that serves every extension. Changing the origin revokes all outstanding frame URLs and sign-in codes and changes enabled package revisions. Open tabs reload their extensions on the next registry refresh.

## Connect an extension backend

1. Save the settings with `enabled: false` and an `api_url` such as `https://billing.example.net`. It must be an origin without a path. Plain HTTP is limited to loopback development. Changing the origin clears the old secret.
2. Issue a secret, store it on the billing service, then enable the extension using the new revision. Only the secret hash is stored by vPanel.
3. In the extension, call the JS bridge's `await authorize()`. Send the resulting code to your service using `context.apiUrl`, a POST body and omitted credentials. The sandbox sends an opaque origin. Handle the CORS preflight for the exchange endpoint and use a credentialless response. Origin alone proves nothing.
4. Your service sends `POST /v1/extensions/vertex.billing/exchange` to the configured **vPanel API** with `Authorization: Bearer <extension-secret>`, `Content-Type: application/json` and `{"code":"<one-time-code>"}`. A successful response includes `data.user_id` and `data.instance_id` as strings. The instance ID is null on a workspace page. The code expires after 60 seconds. Only one exchange can succeed.
5. Use that identity to authorize the requested operation against your own records. Instance visibility does **not** imply permission to view an invoice, change a subscription or run panel admin actions. If your service calls vPanel through an SDK, give it a separate, narrowly scoped API key.

## Follow the request in Rust

- [Routes](../crates/vpanel-api/src/api/extensions.rs) split admin operations, signed-in launches, backend exchange and the isolated asset listener. [Handlers](../crates/vpanel-api/src/handlers/extensions.rs) bound uploads, parse revisions and set response headers.
- [Package::read](../crates/vpanel-api/src/services/extensions/package.rs) validates the archive, manifest, page references, slot targets and assets in memory. The limits are 10,000,000 bytes compressed and expanded, 512 ZIP entries and a 32 KiB manifest. Use relative paths and external JS and CSS.
- [ExtensionService](../crates/vpanel-api/src/services/extensions/mod.rs) rechecks permissions and records admin edits in the same transaction as the [database changes](../crates/vpanel-api/src/db/extensions.rs). Each successful change invalidates outstanding tickets.
- [Runtime](../crates/vpanel-api/src/services/extensions/runtime.rs) returns visible packages through `GET /me/extensions`. Both `POST /me/extensions/{slug}/launch` and `POST /me/extensions/{slug}/authorize` accept `{"revision":"123","instance_id":"456"}`. Omit the instance on workspace pages. Launch returns the isolated asset base URL. Authorize returns a one-time code for the configured backend. Exchange rechecks the original session and any instance access.
- [Migration](../db/migrations/20261221000100.001_extensions/up.sql) stores packages, extracted assets, audiences and hashed tickets in PostgreSQL. All replicas can serve the same installation.
