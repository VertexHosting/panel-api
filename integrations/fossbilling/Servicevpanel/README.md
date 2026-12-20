# vPanel for FOSSBilling

This module adds a **Vpanel** product type to FOSSBilling 0.8.9. FOSSBilling handles checkout, invoices, renewals and cancellation. The module calls vPanel directly over HTTPS. vPanel picks a vNode and allocates ports. No separate provisioning server or database is required.

## Install

1. Use a vPanel API build with panel-owned API keys, automatic placement and instance suspension. Check that the selected location has a healthy vNode accepting deployments and a managed default IPv4 bridge.
2. In **vPanel → Admin → API keys**, create a dedicated panel key. Start with **Basic provisioning** and add `users.view`, `instances.assign`, `instances.suspend` and `instances.unsuspend`. Add the optional grants below only as needed.
3. Set the environment variables below for **both** the PHP process serving FOSSBilling and the PHP command running its cron. Reload PHP-FPM after changing its environment. With PHP-FPM you can pass individual variables through the pool configuration, for example `env[VPANEL_API_KEY] = $VPANEL_API_KEY` if the service already receives the key. The module uses PHP's `getenv()`. It does not read a .env file.
4. Extract the archive **inside** the FOSSBilling `modules/` directory. Check for `modules/Servicevpanel/Service.php`. Enable vPanel under Extensions. PHP needs cURL and mbstring. The module creates `service_vpanel` in the FOSSBilling MySQL database.
5. Configure outgoing mail and enable email verification in FOSSBilling. Run the usual billing cron. After upgrading, reconnect hooks so both `onAfterClientOrderCreate` and `onAfterAdminCronRun` are registered.
6. Create a product of type **Vpanel**, set pricing and choose setup **after payment**. Disable quantity selection. Open the product's configuration tab, fill in the plan and save it before listing the product.

### Server environment

```dotenv
VPANEL_API_URL=https://api.panel.example.com
VPANEL_URL=https://panel.example.com
VPANEL_API_KEY=vpa_REPLACE_WITH_YOUR_PANEL_KEY
VPANEL_INVITE_USERS=0
```

The API URL may include a trailing `/v1`. The website URL is for links from customer orders and the staff area. Both must use HTTPS. Use the final addresses since redirects are disabled. Keep the key in server secrets and rotate it before expiry. Its grants apply across the panel.

For Docker, mount a read-only JSON file at `/run/secrets/vpanel.json` in the app and any separate cron container. Use the same variable names as JSON keys with string values. When this file exists it replaces all four environment settings, so a cron job with a different environment still uses the same server and credential. Restrict the file to the PHP service account. After rotating a bind-mounted file, recreate the app container to pick up the replacement.

With invites off, the customer needs a vPanel account with the same verified email as their billing account. With `VPANEL_INVITE_USERS=1`, a missing account receives a vPanel setup email. Configure outgoing mail in vPanel first. Customers set their own passwords.

| Optional feature | Additional key permissions |
| --- | --- |
| Invite customers | `users.create` |
| Stored blueprint | `blueprints.view`, `blueprints.use`, `instances.reinstall` |
| Blueprint menus | `instances.menus_manage` for instance menus, `instances.app_menus_manage` for app menus, and `instances.exec` for scripts |
| Publish ports | `vnodes.networking`, `instances.networking`, `instances.ports` |

## Configure a product

Each product targets one location. Offer separate products for different locations. Use the decimal location ID from `GET /v1/vnode-locations`. A typical plan is a container running `debian/13` with 1 CPU core, 1024 MiB memory and 10240 MiB disk. Leave architecture blank to accept any matching node or specify an architecture such as `x86_64`.

For a plain instance leave the blueprint ID empty. To install an application, upload a reviewed .vbp to vPanel and copy its stored ID. Supply the package SHA-256 to pin that exact version. Enter blueprint variables as a JSON object with quoted values, for example `{"PORT":"8080"}`. Keep credentials out of product settings. FOSSBilling stores the plan in its database.

Public ports default to `[]`. To publish an application listening on TCP 8080, enter the following in **Public ports**.

```json
[
  {"name":"web","protocol":"tcp","guest_port":8080}
]
```

Use the application's port names. vPanel picks a free public port. Each entry can also specify a pool name in `pool` or a fixed number in `public_port`. The upstream network and firewall must allow the public port. Blueprint port suggestions alone do not publish anything.

## What happens to an order

- The module saves the administrator's plan at first activation. A customer can select the billing period. The server validates a quantity of one and ignores client-supplied provisioning settings.
- Checkout can request activation before MySQL commits the order. The module waits for the commit and leaves the order in **Pending setup**. Cron checks up to ten orders per run and skips outstanding invoices and unverified billing accounts.
- The staff vPanel tab shows the current wait. `billing` requires a verified FOSSBilling address, `queued` waits for cron and `waiting` requires the customer to finish vPanel account setup. After verification, cron resumes the same order. An address with a `+tag` counts as a separate account.
- For a verified customer, the module checks capacity and asks vPanel to create `Order-<order ID>`. It saves the instance ID before assigning the account. **Open vPanel** appears on the active order. Installation may still be running.
- Renewal reuses the same instance. Billing suspension and cancellation request a stop and block access. Restoring access leaves the power state alone. Order deletion also requests suspension. **No action deletes the guest or frees its storage.** Review retention and remove retired guests manually. Uninstalling keeps the order mappings.
- Moving an instance to a workspace, changing owners or changing the configured API endpoint requires staff review. Product edits apply to new mappings. Existing orders keep their saved plan.

## Troubleshooting

In the staff order view, check the vPanel tab. FOSSBilling can record a failed activation in the history when setup is deferred. The checkout hook and cron restore the current status to **Pending setup** for those waits. Older orders in `new` that failed billing verification before version 0.1.2 need a manual retry after verification. For missing capacity, check the vNode's deployment flag, resources, bridge and available ports. A retry in `assigning` uses the recorded ID. If suspension fails, check both panel access and guest power before retrying.

If an order stays in `creating`, a request might have succeeded without returning an ID. **Don't submit another create request.** Check the vPanel audit log, instance inventory and vNode inventory. Wait for in-flight work to finish. Inspect the mapping in the FOSSBilling database, replacing 123 with the actual order ID.

```sql
SELECT order_id, state, endpoint, user_id, instance_id
FROM service_vpanel WHERE order_id = 123;
```

If you confirmed the exact matching guest, register it in vPanel first if needed. Verify it is unassigned or belongs to the expected user. Save its **panel** instance ID and retry activation from FOSSBilling.

```sql
UPDATE service_vpanel
SET state = 'assigning', instance_id = 'REPLACE_WITH_PANEL_INSTANCE_ID'
WHERE order_id = 123 AND state = 'creating' AND instance_id IS NULL;
```

Only if you confirmed that no guest was created anywhere, set `state = 'new'` instead with the same guard, then retry. If uncertain, keep the order on hold.
