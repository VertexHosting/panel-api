# Create and manage accounts

Choose Users for panel accounts. To give an existing account access to just one team, use a workspace invitation instead.

## Add an account

1. Open [Users](/admin/users) and choose **Create user**. Enter their name, username and email.
2. Leave **Set password manually** off to send a one-time email link. The recipient chooses their own password. If you set an initial password instead, they still need to verify their email.
3. Check the account’s state. The available email action depends on whether the person needs setup, verification or a password reset. Confirm the recipient before sending another link.

A new user starts with the default permissions. [Assign a role](/help/roles) only if they need platform capabilities. For access to a guest, [assign the instance](/help/create-instance) or [invite them to a workspace](/help/sharing).

## Help someone who can’t sign in

Search by name, username or email and check whether the account is disabled or still waiting for verification. A reset email won’t enable a disabled account. Changing an email address ends active sessions and requires verification at the new address.

## Suspend or remove access

For a single device, use the account’s **Sessions** controls. Signing out all devices leaves personal API keys active. **Disable** ends all sessions, revokes personal API keys and invalidates outstanding links. Panel keys stay active. Enabling the account again keeps its existing roles.

Transfer or remove any workspaces the user owns before deleting their account. Both deletion modes end sessions, remove roles and workspace memberships, and leave personal instances unassigned.

> **Delete permanently** frees the username and email for reuse. Turn on **Soft delete** to keep the account record and reserve both. Type the username to confirm.

If you can’t edit an account, check the [role hierarchy](/help/roles).
