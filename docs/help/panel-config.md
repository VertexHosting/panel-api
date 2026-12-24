# Manage panel settings and appearance

A preset stores the default layout, the panel name and whether new users can register. Sign-in and registration always use the active preset.

## Choose your own appearance

Open [Preferences](/preferences) and select **Desktop**, **Cloud**, **Studio** or a theme your administrator made available. Your selection saves automatically to your account. Choose **Panel default** to follow changes to the active preset again.

If a theme makes the panel hard to use, open `/preferences?safe-theme=1`, select **Panel default** or a built-in layout, then choose **Exit safe mode**.

## Show or hide vPanel branding

Open [Panel config](/admin/config) → **Email and frontend** and toggle **Show vPanel branding**. It's on by default and saves immediately across all presets.

The switch controls the credits below sign-in and registration, **About vPanel** in the account menu and the Vertex logo and credit in account emails. It also controls the version link in the Desktop sidebar or the Cloud and Studio footer. Your panel name and theme stay the same.

## Change email delivery or the frontend URL

Open [Panel config](/admin/config) and find **Email and frontend**. These settings apply to every preset. Each button requires a separate permission.

SMTP and Resend both send HTML and plain-text versions of each account email. When branding is on, the message includes the logo so the email app can display it without downloading a remote image.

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

Browse other pages to try the layout. The preview stays in this tab. Choose **Exit preview** in the header or reload to return to your own appearance.

To publish the preview, return to **Panel config**, choose **Use in active preset**, review the settings and choose **Save and apply**. You need permission to edit and activate presets.

## Make a theme

1. Choose [Open theme editor](/admin/config/editor) in **Panel config → Themes**. Start with a new package or choose **Open file** for a local `.vpt`. The pencil next to a saved theme opens it in the same editor.
2. Pick a layout and palette under **Colors**. Select an element in the sample to edit its style. Use **Branding** for your logo or background.
3. Choose **Review** to set the author, version, filename and optional thumbnail. Switch to **Advanced mode** for the full stylesheet, manifest and assets.
4. Choose **Validate** to check the package, then **Preview** to try it with custom CSS. Press Escape to return. **Download** gives you the finished file without saving anything to the library.
5. **Save to library** adds the theme without publishing it. Use **Save as copy** to keep the original. You can replace an existing theme only when no preset uses it and **Show in Preferences** is off.

## Import a theme

A theme is a `.vpt` package with a stylesheet and optional images or fonts. It extends one of the three layouts. Only use packages you trust. CSS can change or hide controls across the panel, including the sign-in page.

1. In [Panel config](/admin/config), find **Themes**. Download **Aurora** or **Ichigo** under **Examples** to try a sample. Choose **Import theme** and select the sample or your own file up to 10 MB.
2. Choose **Preview**. You can visit other pages in this tab. Press Escape or reload to leave the preview.
3. Turn on **Show in Preferences** to offer the theme as a personal choice. To set the panel default instead, choose **Use theme**, check the active preset and select **Save and apply**.

Both options make the CSS and bundled assets public. Hiding or deleting a personal choice returns everyone who chose it to **Panel default**. Hiding it leaves any preset using it unchanged.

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
