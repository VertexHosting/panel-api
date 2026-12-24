# vNode locations and registrations

Inventory writes change vPanel's registrations. Monitoring uses read-only requests
to vNode. Networking POST, PUT and DELETE requests make changes on the registered node.
Reconciliation may reapply pending interface and forward changes. `created_by` records
attribution. Administrative routes require `admin.access` and the listed permissions.
All IDs are decimal strings in JSON.

## Public location directory

`GET /v1/public/locations` lists locations marked public without requiring sign-in.
For example, `GET /v1/public/locations?country_code=PL&city=Warsaw` matches
both filters, ignoring case. Use `limit` and `before` to paginate.

Each entry includes its ID, label, slug, display position, geographic fields
(including coordinates), `accepts_deployments` and `has_eligible_nodes`.
Descriptions, provider and datacenter names, creator details and vNode
registrations stay private. Use approximate coordinates if sharing a city.

`has_eligible_nodes` is true when the location is open and at least one
registered vNode accepts deployments and is outside maintenance. This is a
configuration check. Use the authenticated [placement preview](instances.md#automatic-placement)
with the requested resources to check current health, capacity and networking.
Recheck visibility when accepting a customer order. Administrators can still
deploy to private locations.

## Location routes

| Method | Route under `/v1` | Permission |
| --- | --- | --- |
| GET | `/vnode-locations` | `locations.view` |
| POST | `/vnode-locations` | `locations.create` |
| GET | `/vnode-locations/{id}` | `locations.view` |
| PATCH | `/vnode-locations/{id}` | `locations.update` |
| DELETE | `/vnode-locations/{id}` | `locations.delete` |

Create returns 201:

```json
{
  "label": "Warsaw",
  "slug": "warsaw",
  "description": "Primary Warsaw location",
  "color_hex": "7C3AED",
  "country_code": "PL",
  "city": "Warsaw",
  "region": "Masovia",
  "latitude": 52.23,
  "longitude": 21.01,
  "timezone": "Europe/Warsaw",
  "provider": null,
  "datacenter": null,
  "is_public": false,
  "accepts_deployments": true,
  "position": 0
}
```

Labels contain 2–100 characters. Slugs contain 2–64 lowercase letters/digits
separated by single hyphens and are unique. Description and color are optional;
descriptions contain 1–5000 characters, colors six hexadecimal characters without
`#`. Colors are normalized to uppercase. PATCH accepts these same fields; omitted
fields stay unchanged and explicit null clears optional fields.

All geographic and provider fields are optional. Supply a two-letter country
code, a database-recognized time zone, and at most 100 characters per text field.
Use latitude from −90 to 90 and longitude from −180 to 180. Set or clear both
coordinates together. Existing and new locations default to private, with
deployments enabled. Publishing is independent of accepting new deployments.

Lists accept `before` and `limit` (default 50, maximum 100). The `data` object is
`{ "locations": [...], "next_cursor": "..." }`. Deletion returns 200, or 409 if any
vNode still references the location. Slug collisions return 409. Both location
lists include `has_eligible_nodes` and sort by nonnegative `position` ascending,
then ID descending. Pass the previous page's `next_cursor` as `before`.

## vNode routes

| Method | Route under `/v1` | Permission |
| --- | --- | --- |
| GET | `/vnodes` | `vnodes.view` |
| POST | `/vnodes` | `vnodes.create` |
| GET | `/vnodes/{id}` | `vnodes.view` |
| PATCH | `/vnodes/{id}` | `vnodes.update` |
| DELETE | `/vnodes/{id}` | `vnodes.delete` |
| PUT | `/vnodes/{id}/endpoint` | `vnodes.update_endpoint` **and** `vnodes.rotate_credentials` |
| PUT | `/vnodes/{id}/credentials` | `vnodes.rotate_credentials` |
| POST | `/vnodes/{id}/credentials/rewrap` | `vnodes.rotate_credentials` |
| PUT | `/vnodes/{id}/maintenance` | `vnodes.set_maintenance` |

Create returns 201:

```json
{
  "location_id": "<location snowflake>",
  "label": "Warsaw 01",
  "description": "Primary Incus host",
  "endpoint": "http://10.0.0.10:22014/v1",
  "api_token": "<raw vNode bearer token, without the Bearer prefix>",
  "maintenance_mode": false,
  "accepts_deployments": true,
  "load_offset": 0
}
```

The location must exist. Labels/descriptions use the location rules. Maintenance
defaults to false. API tokens contain 1–4096 visible ASCII characters without
spaces; tokens are never trimmed. The request size limit remains 16 KiB.

`api_token` is write-only. Registration metadata includes the ID, location ID,
label, description, endpoint, maintenance flag, load offset, attribution and
timestamps. The API never returns the raw token, token hash or encrypted bytes.
There is no general-purpose encrypt/decrypt HTTP route or token-read
route. Successful writes return metadata even when the actor does not separately
hold the GET permission.

PATCH accepts `location_id`, `label`, `description`, `accepts_deployments`
and `load_offset`. An explicit null
clears the description. IDs must be strings. Endpoint, token and maintenance changes use their
own routes so a metadata editor cannot silently rotate credentials or redirect a
stored secret.

Endpoint changes require an API token to be supplied again:

```json
{
  "endpoint": "https://vnode-02.example.com/v1",
  "api_token": "<token for the destination>"
}
```

This also requires both endpoint-update and credential-rotation permissions.
The server does not silently reuse the previous token for a different endpoint.

Credential replacement uses `{ "api_token": "..." }`. Rewrap takes no body and
retains the existing token while re-encrypting it with the active key. Maintenance
uses `{ "maintenance_mode": true }` and suspends workspace guest controls and new instance creation. Monitoring and admin controls remain available.

Lists accept `before`, `limit`, optional `location_id` and optional
`maintenance_mode=true|false`. The `data` object is
`{ "vnodes": [...], "next_cursor": "..." }`. Missing resources return 404 and
canonical endpoint collisions return 409. Deleting a registration removes its
stored token; it does not delete anything on the remote host.

## Choosing a vNode

Set `accepts_deployments` to false on a location or registration to pause new
instances there. Registration responses include both the vNode's own switch
(default true) and the read-only `location_accepts_deployments`. Pausing the
location preserves each node's individual setting. Existing workloads, customer
access and imports are unaffected.

Request `GET /v1/vnodes?location_id=<id>&maintenance_mode=false` and follow
`next_cursor` until it is null. Use the same location ID across pages. With
`vnodes.report`, each eligible node includes the following fields alongside its
registration metadata.

```json
{ "load_score": 40, "load_offset": 15, "placement_score": 55 }
```

- `load_score` is the latest vNode reading, from 0 to 100. A lower score means less load.
- `load_offset` is a registration setting. POST and PATCH accept an integer from
  -100 to 100. New and existing registrations default to 0.
- `placement_score` adds the offset to the measured load and clamps the result
  to 0–100. A positive offset favors other nodes. Maintenance or a deployment
  pause on the node or location suppresses placement even with a negative offset.

The list uses cached readings. Skip nodes with no `placement_score`. Zero is valid.
Scores are absent for unavailable, stale or incomplete readings and older vNodes.
The offset never changes resource limits or allocates capacity. To let vPanel
choose a compatible host, [create by location](instances.md#automatic-placement).
Use `POST /v1/instances/placement` to preview a choice without reserving it.

`GET /v1/vnodes/{id}/report` includes `load_offset` and nullable `placement_score`.
`sample.host.load` contains the unadjusted `score` and the `cpu`, `memory` and
`disk` percentages. Each history entry includes the unadjusted `load_score`.
The separate `load_average` field contains Linux load averages.

## Monitoring and diagnostics

Under `/v1`, each GET requires `vnodes.view` plus the permission below.

| Path | Permission | Response data |
| --- | --- | --- |
| `/vnodes/{id}/health` | `vnodes.health` | Status, check time, public ping and authenticated API latency, error categories, inventory and storage availability |
| `/vnodes/{id}/report` | `vnodes.report` | Health, latest host sample, recent utilization and status history |
| `/vnodes/{id}/instances/stats` | `vnodes.guest_stats` | Sample time and guest metrics keyed by instance ID |
| `/vnodes/{id}/networks` | `vnodes.networking` | Network names, state, ownership and bridge details |
| `/vnodes/{id}/networking/capacity` | `vnodes.networking` | IP and port pool availability, assignments and free port ranges |

Each vPanel API process starts a health sweep every 30 seconds, including
registrations in maintenance. The list includes cached `health` for callers with
`vnodes.health` once a check has completed since the last registration update.
The list itself never triggers probes. Cached summaries older than 90 seconds
show as stale.

Health and report requests share an in-flight check and reuse a result for four
seconds. vPanel checks the public root and the authenticated `/v1/host/stats` in
parallel. A successful authenticated sample can establish health even when a
proxy blocks the public ping. Check `ping_error` and `api_error` independently.

- `online` indicates a responsive API with inventory and storage readings.
- `degraded` indicates an API problem, missing inventory or storage, or unknown guest states.
- `unauthorized` indicates a rejected vNode token.
- `offline` indicates a connection, DNS or timeout failure with no successful ping.
- `stale` indicates a sample clock more than 90 seconds from the check time or an old list summary.

An offline vNode still returns a 200 health or report envelope. A failed host
request yields `sample: null`. A null measurement means unavailable. Provisioning
headroom is an estimate, especially when `limits_complete` is false. Recent
history holds up to 120 checks per vNode in process memory and resets on restart
or credential ciphertext change. No historical database is required.

The pool card prefers `host.storage.pool_used_bytes`, a direct measurement of
space under the Incus directory pool including images and snapshots. Its
`pool_sampled_at_ms` timestamp is independent of CPU and memory sampling.
For vNode f040ab9, the accompanying [collector patch](patches/vnode-directory-usage.patch)
adds these optional fields. Install it on the node to enable directory readings.

Without a direct reading, the card shows measured guest root disks or a labeled
configured limit if Incus supplies no measurements. History keeps the direct
reading (`pool_used_bytes`) separate from guest usage (`pool_disk_bytes`).
An empty inventory gives zero guest bytes. `pool_disk_partial` flags incomplete
guest coverage. The separate backing storage counters and historical `storage`
percentage may include unrelated files on a shared filesystem.

Instance and network details are requested on demand. Upstream failures on
these routes return 502 or 504. A rejected node credential never invalidates
the caller's panel session. Busy monitoring workers can return 503.

## Networking changes

Each write under `/v1/vnodes/{id}` requires `vnodes.view`, `vnodes.networking`
and its individual permission. These permissions are disabled by default.

| Method and suffix | Additional permission | Success |
| --- | --- | --- |
| `POST /networks` | `vnodes.create_network` (91) | 201 with bridge state |
| `POST /ip-pools` | `vnodes.create_ip_pool` (92) | 201 with address capacity |
| `POST /port-pools` | `vnodes.create_port_pool` (93) | 201 with available port ranges |
| `POST /networking/reconcile` | `vnodes.reconcile_networking` (94) | 200 with `pass_completed: true` |
| `PUT /networks/{name}` | `vnodes.update_network` (97) | 200 with bridge state |
| `DELETE /networks/{name}` | `vnodes.delete_network` (98) | 200 with `deleted: true` |
| `PUT /ip-pools/{name}` | `vnodes.update_ip_pool` (99) | 200 with address capacity |
| `DELETE /ip-pools/{name}` | `vnodes.delete_ip_pool` (100) | 200 with `deleted: true` |
| `PUT /port-pools/{name}` | `vnodes.update_port_pool` (101) | 200 with port capacity |
| `DELETE /port-pools/{name}` | `vnodes.delete_port_pool` (102) | 200 with `deleted: true` |

With `vnodes.view` and `vnodes.networking`, GET each collection or append
`/{name}` to inspect one network, IP pool or port pool. The address and port
collections load independently. Address ranges use `first` and `last` strings.
IPv6 capacity is a decimal string to preserve exact counts. Port ranges use
numeric `start` and `end` values.

PUT replaces the settings using the same input format as creation. The URL
provides the immutable name. Pass both families explicitly when editing a
bridge. A bridge with custom blocked destinations requires its original list,
which vNode does not expose on GET. Adopted bridges can be read-only. Release
assignments before editing an IP pool or deleting either type of pool. Remove
dependent pools and interfaces before changing bridge addressing or deleting a bridge.

Creation and replacement accept JSON up to 64 KiB. Bridge names allow 15 characters and pool
names allow 48. Use letters, digits, hyphens and underscores, starting with a
letter or digit. New bridges default to automatic IPv6 and IPv4 with NAT and DHCP. Explicit null
disables a family. Enabled families support an address with prefix or `auto`,
NAT and DHCP switches, and explicit DHCP ranges for manual subnets. DNS modes
are `managed`, `dynamic` and `none`. Use explicit DHCP ranges or disable DHCP before creating a static pool. vNode uses stateful DHCPv6.

Pools require an active managed bridge. Keep IP ranges inside a single subnet
and separate from DHCP. A public pool requires NAT disabled for that family.
Port pools accept up to 4,096 TCP or UDP ports. Replace the documentation
address below with an IP configured on the node before submitting.

#### Allocations

Open **Administration → vNodes → Allocations** on the chosen vNode. Use
**Add allocations** to create a port pool for a local IP, protocol and managed
bridge. Enter individual ports or ranges such as `8080, 25000-25100`. TCP
and UDP use separate pools. Select the pool name to edit its ranges and
reservations. While ports are assigned, keep the same bridge, protocol and
listen address. Every assigned port must stay in the pool and outside reservations.
The optional `assigned_ports` field lists those ranges on supported vNodes.

**Assign** maps a free port to a guest port on a compatible interface. IPv6
needs a static IPv6 address on the same bridge, and IPv4 needs a static IPv4
address. The guest application must listen on the guest port. Configure any
upstream firewall or NAT separately. **Release** removes the entire named
forward, including every port in a range.

`GET /v1/vnodes/{id}/allocations` returns `instances` with the panel ID, name
and live `networking` for each registered guest. It requires `admin.access`,
`vnodes.view`, `vnodes.networking`, `instances.view` and `instances.networking`.
Use `before` with `next_cursor` to continue. The page size defaults to 50 and
accepts `limit` from 1 to 100. A null `networking` means the guest could not be
read. Only ranges reported available by `GET /port-pools` qualify as free.
Direct forwards also appear in the inventory. vNode owns the actual claims.

#### Public address aliases

Use **Allocations → IP aliases** to map a listen IP to a public address for
all TCP and UDP forwards using that IP on this vNode. The network path and
ports stay unchanged. With a tunnel, configure the upstream forwarding separately.

`GET /v1/vnodes/{id}/allocation-aliases` lists the mappings and requires
`admin.access`, `vnodes.view` and `vnodes.networking`. A `PUT` to the same route
also requires `vnodes.manage_allocation_aliases` (103).

```json
{ "listen_address": "10.0.0.3", "public_address": "203.0.113.10" }
```

Supply a same-family IP or DNS hostname without a port. Use an empty
`public_address` to clear the alias. Admin views keep the original listen IP.

#### Create managed network

```json
{
  "name": "tenantbr0",
  "ipv6": {
    "address": "fd00:44::1/64",
    "nat": true,
    "dhcp": true,
    "dhcp_ranges": [
      "fd00:44::100-fd00:44::1ff"
    ]
  },
  "description": "Tenant bridge",
  "ipv4": {
    "address": "10.44.0.1/24",
    "nat": true,
    "dhcp": true,
    "dhcp_ranges": [
      "10.44.0.100-10.44.0.199"
    ]
  },
  "dns_mode": "managed",
  "dns_domain": "tenant.example",
  "dns_nameservers": [],
  "blocked_destinations": []
}
```

#### Create IP pool

```json
{
  "name": "guest-v6",
  "network": "tenantbr0",
  "addresses": [
    "fd00:44::10-fd00:44::ff"
  ],
  "reserved": [
    "fd00:44::11"
  ],
  "public": false
}
```

#### Create port pool

```json
{
  "name": "shared-tcp",
  "network": "tenantbr0",
  "listen_address": "2001:db8::10",
  "protocol": "tcp",
  "ports": [
    {
      "start": 25000,
      "end": 25100
    }
  ],
  "reserved": [
    {
      "start": 25035,
      "end": 25039
    }
  ]
}
```

#### Reconcile networking

Send an empty POST. vPanel translates the upstream 204 into a JSON response.
A completed pass can leave individual conflicts unresolved. Refresh the
networks and capacity views to inspect the result.

The panel records the request before dispatch and a separate outcome with the
same operation ID. A timeout or disconnect can leave the outcome unknown.
Inspect the node before retrying. The panel never automatically retries writes.
Validation failures return 400, missing resources 404 and conflicts 409. Upstream
authentication and connectivity failures use 502 or 504.

## Endpoint policy

Use the intended vNode API base URL, normally ending in `/v1`. Optional reverse
proxy path prefixes are retained. The URL parser normalizes the scheme/host and
standard ports, and trailing slashes are removed before uniqueness checks.
Credentials, query strings, fragments, control characters and URLs over 2048 bytes
are rejected.

The client prefers validated IPv6 addresses and retains IPv4 fallbacks. Enclose IPv6 literals in brackets, as in `http://[fd00:44::1]:22014/v1`.

Public endpoints require HTTPS. HTTP is allowed for:

- IPv4 private ranges and loopback.
- RFC 6598 shared addressing (`100.64.0.0/10`, including common private overlays).
- IPv6 unique-local addresses and loopback, including private IPv4-mapped addresses.
- `localhost`, or DNS names whose resolved addresses are all in those ranges.

HTTP DNS resolution has a two-second timeout. Unavailable DNS returns 503; mixed
public/private answers are rejected. Unspecified and link-local/metadata addresses
are not accepted as private HTTP endpoints. HTTPS endpoints are stored without a
connectivity probe or DNS lookup.

At connection time vPanel checks and pins resolved addresses, disables redirects
and proxies, and appends `/v1` when absent. Only the supported authenticated vNode routes
receive the decrypted bearer token. The public ping is anonymous. Each response
is limited to 4 MiB. Monitoring requests use a ten-second timeout and network resource requests allow up to sixteen seconds. Use HTTPS or a trusted
encrypted overlay to protect credentials in transit.

## Encryption configuration

```dotenv
ENCRYPTION_KEYS=1:<base64-encoded-32-byte-key>
ENCRYPTION_ACTIVE_KEY_ID=1
```

Generate key material with `openssl rand -base64 32`. Every key is 32 cryptographically
random bytes, encoded with standard base64. Keys are not passwords. Key IDs are
unique positive 32-bit integers. Multiple retained keys use comma-separated
`id:base64-key` entries. The active ID must exist in the keyring.

A persistent key was generated in the local development `.env` during setup; its
file mode is 600 and it is ignored by Git. Key material is not included in
`.env.example`, Postman exports, responses, audit events or startup logs.
Store deployment keys in the deployment's secret configuration, separately from
the database. Back up the keyring securely: restoring the database alone is not
enough to recover its encrypted API tokens.

The service uses full-round XChaCha20-Poly1305 authenticated encryption through
RustCrypto, with a fresh OS-random 24-byte nonce for every encryption. See the
[RustCrypto implementation](https://docs.rs/chacha20poly1305/0.11.0/chacha20poly1305/)
and [libsodium construction reference](https://doc.libsodium.org/secret-key_cryptography/aead/chacha20-poly1305/xchacha20-poly1305_construction).

The byte envelope is:

```text
VPEN | version=1 (1 byte) | key ID (4 bytes, big endian) | nonce (24 bytes) | ciphertext + tag
```

Authenticated additional data includes the envelope identity/version/key ID,
length-delimited purpose `vnodes.api_token`, immutable vNode ID and exact stored
endpoint. Copying ciphertext to another record or changing its bound endpoint
makes authentication fail. Key IDs enable rotation but do not expose key material.
Secret input types cannot be serialized/debug-printed; owned key/plaintext buffers
and cipher keys are zeroized on drop.

Startup scans stored credentials in bounded batches and authenticates each one
before serving. Missing/wrong keys or malformed/tampered ciphertext prevent
startup. Keep every key still referenced by stored rows. Runtime decryption
failures return a generic 500 and never expose the encrypted bytes or plaintext.
Metadata reads do not decrypt tokens.

## Rotating encryption keys

1. Generate a new independent 32-byte key and give it a new ID.
2. Add it to `ENCRYPTION_KEYS` on every API process, retaining all old keys.
3. Set `ENCRYPTION_ACTIVE_KEY_ID` to the new ID and restart the API processes.
4. POST `/vnodes/{id}/credentials/rewrap` for each affected registration. The raw
   vNode token is retained; no caller needs to read it.
5. In **Panel config → Email and frontend**, replace or re-enter any stored
   Resend API key and SMTP password, including the inactive provider's credentials.
   This encrypts them under the new key ID. vNode rewrap only covers vNode tokens.
6. Retire an old key only after no stored credential references it and all writers
   have switched to the new active key. Keep keys required by retained backups.

Never replace the bytes associated with an existing key ID. Token rotation is a
separate operation: PUT credentials replaces the actual token used with the vNode,
while rewrap changes only its at-rest encryption. The current routes do not update
or revoke tokens on the remote vNode; coordinate remote token changes separately.

## Transactions and auditing

Inventory writes re-authorize under the same access-control transaction lock used
for role changes. Node rows are locked before endpoint/credential updates. Location
references are protected against concurrent deletion. Audit events commit in the
same transaction as the mutation, using a whitelist of non-secret fields.

Events use resource types `vnode_location` / `vnode`, resource IDs and actions such
as `location.created`, `vnode.endpoint_changed`, `vnode.credentials_rotated` and
`vnode.credentials_rewrapped`. `/access/audit-log` exposes these events under
`audit_log.view`, alongside the existing role events. Failed local inventory writes roll back both
the data change and audit event.
