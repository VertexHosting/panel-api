# Outbound webhooks

Open **Administration → Webhooks → Preview event**. Choose **Instances → Instance suspended**.
The sample uses instance `46` on vNode `2`. Try instance `47`, then click **Match sample**.
The preview only changes the example in your browser.

## Connect a receiver

1. Click **New webhook**. Give it a name and a public HTTPS URL. The API checks
   the destination before saving and again on each attempt. Redirects are disabled.
2. Save the signing secret in your receiver's secret store. You only see it once.
3. Expand the endpoint and click **Add subscription**. Choose a category and event.
   Leave all selectors on **Any** for panel-wide delivery. Choose a vNode to narrow
   the instance list. Choose an instance to see its applications. All filters must match.
4. Open **Deliveries** to see attempts, HTTP status, errors and the event data.

## Choosing events

The [event catalog](../crates/vpanel-api/src/webhooks/events.rs) and
`GET /v1/webhooks/events` list every event, its allowed filters and, in the API
response, a sample message. Categories cover accounts and sessions, roles, keys,
workspaces, instances, vNodes, locations, applications, menus, files, backups,
blueprints, themes, extensions, panel settings and webhooks.

| Example event | When it fires | Data | Allowed filters |
| --- | --- | --- | --- |
| `users.created` | Registration or admin creation commits, before email verification | `user_id` | None |
| `instances.suspended` | The panel suspends access to an instance, even if vNode cannot confirm shutdown | `instance_id`, `vnode_id` | `instance_id`, `vnode_id` |
| `instances.start_requested` | The panel records an authorized start request | `instance_id`, `vnode_id` | Both |
| `instances.started` | vNode confirms the start request | `instance_id`, `vnode_id` | Both |
| `files.updated` | An editor save succeeds | `instance_id`, `vnode_id`, optional `application_id`, `path` | All four |
| `backups.creation_accepted` | vNode accepts a backup job for processing | `instance_id`, `vnode_id` | Both |

These events describe operations through vPanel. They do not monitor changes made
directly on a guest or vNode. A request can fail after a `_requested` event.
A job can still be running after an `_accepted` event. A restart goes through
stop and start, so subscribing to all three actions can produce three deliveries.

Panel IDs are decimal strings. Application IDs are 32 lowercase hexadecimal
characters and require an `instance_id`. File paths match exactly, with no glob
expansion. For example, use `{"instance_id":"46","path":"/config/settings.toml"}`
with `files.updated` to watch saves to a specific file. For a move, `path` is the
source. File contents, scripts, credentials and command text are excluded.

Each matching subscription gets its own POST. A panel-wide
subscription and one for instance `46` both receive the same suspension with a
shared `event_id`, separate `subscription_id` values and distinct `webhook-id` headers.
The `filters` object shows which scope matched. Retrying shutdown on an already
suspended instance does not generate another event.

## Verify the request

Use a [Standard Webhooks](https://github.com/standard-webhooks/standard-webhooks/blob/main/spec/standard-webhooks.md)
verifier with the `whsec_` secret, the original request body bytes and the headers
`webhook-id`, `webhook-timestamp` and `webhook-signature`. Verify before parsing
JSON and reject stale timestamps. The signature is `v1,` followed by the Base64
HMAC-SHA256 of `<webhook-id>.<webhook-timestamp>.<raw body>`. The HMAC key is the
Base64-decoded portion after `whsec_`.

The header timestamp is Unix seconds for this attempt. The JSON timestamp is
the original enqueue time. A typical body looks like this when formatted for reading.

```json
{
  "type": "instances.suspended",
  "event_id": "1001",
  "timestamp": "2026-12-24T00:00:00Z",
  "subscription_id": "101",
  "filters": { "instance_id": "46" },
  "data": { "instance_id": "46", "vnode_id": "2" }
}
```

Deduplicate by `webhook-id` and return a 2xx response after accepting the event.
Delivery order can vary. A retry keeps the same ID and body.

## Admin API

Use a signed-in admin session with `admin.access` and `webhooks.view`. Add
`webhooks.manage` to see full URLs and modify endpoints and subscriptions.
Viewers see the origin only. `webhooks.secrets` permits secret rotation.
The create and rotate responses include `signing_secret` once. Webhook
permissions are unavailable to API keys.

| Method | Path |
| --- | --- |
| GET | `/v1/webhooks/events` |
| GET | `/v1/webhooks/resources/{filter}` |
| GET, POST | `/v1/webhooks` |
| GET, PATCH, DELETE | `/v1/webhooks/{id}` |
| POST | `/v1/webhooks/{id}/rotate-secret` |
| GET, POST | `/v1/webhooks/{id}/subscriptions` |
| GET, PATCH, DELETE | `/v1/webhooks/{id}/subscriptions/{subscription_id}` |
| GET | `/v1/webhooks/{id}/deliveries` |
| GET | `/v1/webhooks/{id}/deliveries/{delivery_id}` |

Create an endpoint with `{"name":"Billing","url":"https://example.com/events"}`.
Add a subscription with `{"event":"instances.suspended","filters":{"instance_id":"46"}}`.
On PATCH, omitting `filters` keeps the previous scope and `{}` explicitly clears it.
Lists return `next_cursor`. Pass it as `before` with an optional `limit` of 1–100.

Use the filter name in a resource lookup, for example `/v1/webhooks/resources/vnode_id`.
Lookups require the corresponding resource view permission. The subscription list
includes a `labels` map for resources the viewer can see. Application choices load
from the selected instance on demand, so opening the list never contacts every vNode.

## Delivery behavior

PostgreSQL commits queued deliveries with panel database changes. After an operation
on vNode succeeds, vPanel queues the confirmation separately. A database outage or
interrupted response at that point can lose the notification. A notification failure
does not undo a remote operation. Each API replica
uses one dedicated listener connection and runs up to four deliveries at once.
Notifications wake workers on commit. A two-second poll catches retries or missed
notifications. A worker can reclaim an unfinished delivery after 30 seconds.

DNS failures, connection errors, timeouts, HTTP 408, 425, 429 and 5xx responses
trigger up to six retries after 5 seconds, 30 seconds, 2 minutes, 10 minutes,
1 hour and 6 hours. A longer `Retry-After` can extend a delay to 24 hours.

- Pausing skips new events and holds pending deliveries until you enable the endpoint.
- Editing a subscription affects future events. Changing the endpoint URL cancels pending
  deliveries. An in-flight request may still reach its original destination.
- Rotating the secret switches new attempts to the new key. Keep the same panel
  encryption keyring on every replica.
- Deleting a subscription removes its pending deliveries and history. Deleting the
  endpoint removes all of its subscriptions. There is no automatic history expiry.
