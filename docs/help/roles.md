# Set up roles and admin access

Roles control panel features and which actions people can take on instances.

## Let customers reinstall their own instances

1. Open a role under [Roles](/admin/roles) and select **Permissions**. Search for `instances`.
2. Under **Own & shared**, enable **Reinstall**. Make sure **View** is enabled there or inherited from **Default permissions**. Enable **Provisioning** if they should also see installer output.
3. Leave **All instances** unchecked for these actions. Save the changes and assign the role.

For a shared instance, a workspace member also needs the action in their workspace permissions or [instance overrides](/help/overrides). A workspace grant can’t exceed what their roles allow.

**All instances** applies to every instance in Administration. It requires **Admin access** and **View** in that column. A dash marks an admin-only action.

> **Reinstall runs code as root inside the instance.** Only grant it to people you trust with the files and applications there.

## Create a role for a reviewer

1. Open [Roles](/admin/roles) and choose **New role**. Give it a clear name such as `Audit reviewer` and choose **Create role**.
2. Open the new role. Under **Permissions**, search for **Admin access** and **Audit log view** in turn. Enable both. The first opens Administration. The second lets the reviewer read audit events.
3. Save the changes. Drag the role into the intended position below your own highest role.
4. Open the role’s **Members** tab. Search existing members by name or username. To add someone, choose **Assign member** and search by name, @username or email. Check the account and confirm **Assign role**.

Opening Administration alone doesn’t grant control of its tools. When a page is missing, check both panel access and the corresponding view permission.

## Connect a billing or provisioning service

1. Give the operator **Admin access**, `panel_api_keys.view` and `panel_api_keys.create`. Add `panel_api_keys.revoke` for people who should be able to disconnect any integration.
2. Open [API keys](/admin/api-keys) and choose **Create panel key**. Give each service a separate key and set an expiration date.
3. Choose **Basic provisioning** for automatic placement and plain instance creation. Add only the actions the service needs. Panel-wide instance permissions apply to every instance.
4. Review the grants, confirm with your password and save the token in the service's secret store. You can only copy it once.

Panel keys keep their grants even if the person who created them leaves. Review these keys separately when removing staff. For your own scripts, create a personal key under [Security](/security).

## Why a permission is still active

vPanel combines **Default permissions** with grants from all assigned roles. Removing a permission from one role leaves it active if another role still supplies it. Moving a role changes its place in the hierarchy. Its grants stay the same.

## Why a change is blocked

You can manage only custom roles below your highest role. You can assign yourself lower roles when you have assignment permission. Other accounts you manage must also be below you. You can delegate only permissions you hold.

**Owner** is protected. **Default permissions** applies to everyone and only an owner can edit it. **Administrator** grants all capabilities but still respects the hierarchy and protected roles.

> **Before granting access**, check the person’s other roles. For a teammate who only needs one guest, use [instance overrides](/help/overrides).
