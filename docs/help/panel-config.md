# Change appearance, panel name or registration

A preset stores the layout, the panel name and whether new users can register. One preset is active for everyone, including visitors on the sign-in page.

## Preview a layout

Open [Panel config](/admin/config) and choose an appearance.

- **Desktop** puts navigation in a collapsible sidebar on wide screens and groups related settings into lists.
- **Cloud** uses a centered navigation bar and individual tiles for instances, workspaces and admin tools.
- **Studio** gives headings more space and uses simple rows on a black background.

Browse other pages to try the layout. The preview stays in this tab. Choose **Exit preview** in the header or reload to return to the published layout.

To publish the preview, return to **Panel config**, choose **Use in active preset**, review the settings and choose **Save and apply**. You need permission to edit and activate presets.

## Prepare a change

1. Open [Panel config](/admin/config). Find the **Active** preset and check its current settings.
2. Choose **New preset**. Use **Preset name** for an internal label such as `Invite only`. Set **Panel name** to the name people should see.
3. Choose an **Appearance** and set **Allow public registration**. Save the new preset. It stays inactive until you choose **Activate**.
4. Review the name, appearance and registration setting, then confirm activation. To switch back, activate the previous preset.

Editing the active preset changes the live panel when you save. Only inactive presets can be deleted.

## What happens when registration closes?

The public sign-up flow closes. Existing users can still sign in, verify their email and recover their passwords. Administrators with the right permissions can still [create accounts](/help/users) and send setup links.

## Check recent changes

Open [Audit logs](/admin/audit) to review recorded actions, the account or system responsible and the time. Compare those times with the issue you’re investigating. Use **Back to latest** to return after paging through older events.

Audit events help identify panel changes. For an application error, look at its [console or log file](/help/console).
