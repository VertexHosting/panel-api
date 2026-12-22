# Manage panel settings and appearance

A preset stores the layout, the panel name and whether new users can register. One preset is active for everyone, including visitors on the sign-in page.

## Change email delivery or the frontend URL

Open [Panel config](/admin/config) and find **Email and frontend**. These settings apply to every preset. Each button requires a separate permission.

- **Edit sender** changes the address and optional name people see on account emails. Both providers use the same sender.
- **Add key** or **Replace key** saves a Resend API key. Check that it can send from your chosen domain.
- **Change URL** changes the address used for account links, including password resets. Set up the new address first, then type the host to confirm. Open the new address to continue managing the panel.

If a typo locks you out, a server administrator can run `vpanel-api --set-frontend-url https://panel.example.com/` with the correct address from the API configuration directory.

## Switch to SMTP

1. Choose **Set up SMTP** and enter the server hostname. Select **STARTTLS** (usually port 587) or **Implicit TLS** (usually port 465). Both require a valid certificate.
2. Enter the SMTP username and password. Turn off authentication only if your relay trusts the panel host. Saving a new server keeps Resend active.
3. Choose **Check connection**. This checks encryption and login without sending email. Check with your provider that the sender address is allowed.
4. Choose **Change provider**, select **SMTP** and confirm. Switching back to Resend keeps the SMTP configuration.

Editing an active SMTP server affects the next email. Changing the server, port, encryption mode or username requires the password again. Your role needs separate permissions to configure SMTP and to switch providers.

## Remove SMTP or pause email

Choose **Remove SMTP** to delete the saved connection and password from vPanel. If SMTP is active, the confirmation offers to switch to a saved Resend key. If there is no key, type **DISABLE** to confirm that all outgoing email will stop. The provider account itself stays unchanged.

To keep your credentials, choose **Change provider → Off** instead. Verified users can still sign in without new IP checks. New registrations, account setup, password resets and email changes need email delivery. Choose a configured provider to resume these features and IP checks.

## Preview a layout

Open [Panel config](/admin/config) and choose an appearance.

- **Desktop** puts navigation in a collapsible sidebar on wide screens and groups related settings into lists.
- **Cloud** uses a centered navigation bar and individual tiles for instances, workspaces and admin tools.
- **Studio** gives headings more space and uses simple rows on a black background.

Browse other pages to try the layout. The preview stays in this tab. Choose **Exit preview** in the header or reload to return to the published layout.

To publish the preview, return to **Panel config**, choose **Use in active preset**, review the settings and choose **Save and apply**. You need permission to edit and activate presets.

## Make a theme

1. Choose [Open theme editor](/admin/config/editor) in **Panel config → Themes**. Start with a new package or choose **Open file** for a local `.vpt`. The pencil next to a saved theme opens it in the same editor.
2. Set the name, filename, version, author and base layout under **Package**. Use **Colors** to pick overrides. You can edit the full stylesheet under **theme.css**.
3. Add images or fonts in **Assets**. Copy a file’s CSS URL and paste it into a declaration, for example `background-image: url("assets/paper.png")`. A separate PNG thumbnail appears in the library.
4. Choose **Validate** to check the package, then **Preview** to try it in the editor. Press Escape to return. **Download** gives you the finished file without saving anything to the library.
5. **Save to library** adds the theme without changing the live panel. When editing a stored theme, **Save as copy** keeps the original. If no preset uses the original and you have permission to replace it, the arrow next to Save offers **Replace original**. Type the original filename to confirm.

## Import a theme

A theme is a `.vpt` package with a stylesheet and optional images or fonts. It extends one of the three layouts. Only use packages you trust. CSS can change or hide controls across the panel, including the sign-in page.

1. In [Panel config](/admin/config), find **Themes**. Download **Aurora** or **Ichigo** under **Examples** to try a sample. Choose **Import theme** and select the sample or your own file up to 10 MB.
2. Choose **Preview**. You can visit other pages in this tab. Press Escape or reload to leave the preview.
3. Choose **Use theme**, check the active preset and select **Save and apply**. To keep it for later, choose the theme in an inactive preset instead.

To remove a theme, edit each preset listed under **Used by** and choose **Built-in appearance** or another theme. Once no preset uses it, you can delete it. Export a copy first if you want to keep the original file.

## Recover from broken CSS

Open `/admin/config?safe-theme=1` on your panel in the address bar. This skips custom CSS in your tab, even through sign-in. Edit the active preset, choose **Built-in appearance** and select **Save and apply**. Then choose **Exit recovery mode**.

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
