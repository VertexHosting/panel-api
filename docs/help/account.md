# Manage your account and sessions

Use the account menu in the upper right to change your details or sign out a device.

## Choose a theme

Open [Preferences](/preferences) and select a layout or theme under **Appearance**. Your choice follows your account across devices. Select **Panel default** to follow the administrator’s choice again. If a custom theme makes the controls hard to see, open [Preferences in safe mode](/preferences?safe-theme=1), select a built-in layout and choose **Exit safe mode**.

## Review a sign-in

When you sign in from a new IP address, check your email. If you started the sign-in, open the latest link, review the address and choose **Approve IP address**. Then sign in again on the original device. You can open the link on your phone.

Links expire after one hour. If the email never arrives, check spam and try signing in again after a minute. vPanel remembers an approved address until 30 days after your last sign-in from it. Changing networks or using a VPN may prompt another check.

If you didn't try to sign in, leave the address unapproved and reset your password immediately.

## Change your name or email

1. Open **Account settings** and choose [Profile](/profile). Your name is the label other people see. Your username can also be used for invitations.
2. To change your email, open [Security](/security) and choose **Email address**. Enter the new address and your current password.
3. Open the confirmation link in the new inbox. Until you confirm, your existing address stays active. Sign in again after the change.

## Update or recover your password

Choose **Password** in [Security](/security) while signed in. If you’re locked out, choose **Forgot password?** on the sign-in page and open the link sent to your email. Changing or resetting your password signs out all devices.

## Review a device

Open [Sessions](/sessions) and look for **This device**. Compare the browser, address and last activity before choosing **Sign out** on another session. A VPN or shared network can change the address you see.

> **Don’t recognise a session?** Sign it out and change your password. **Sign out all devices** also signs out the browser you’re using now.

## Create a personal API key

1. Open [Security](/security) and choose **Create key** under **API keys**. If the button is missing, ask an administrator for the `api_keys.create` permission.
2. Name the integration and choose an expiry. Select only the actions it needs. **View my instances** gives read access to your own and shared inventory. **Basic provisioning** lets the integration create instances and see panel-wide inventory.
3. Use **Review selected** to check the permissions. Panel-wide actions can affect other people’s instances. Enter your current password and choose **Create key**.
4. Copy the key into the integration's secret settings before closing the dialog. You can only see the full key once.

To rotate a key, create its replacement, switch the integration over, then **Revoke** the old key. Signing out leaves keys active. Changing or resetting your password or confirming an email change revokes all your personal keys.
