# Building a vPanel theme

Open **Administration → Panel config → Themes → Open theme editor**.
Choose a layout, palette and branding, then open **Review**. Switch to
**Advanced mode** to edit the manifest, assets and **theme.css** directly.
**Validate** builds the file and checks it with the same parser used for
imports. Choose **Preview** to try it in the editor, **Download** for a
standalone `.vpt` or **Save to library** to make it available to presets.

Use **Open file** to edit a local package. The pencil next to a library
theme opens a stored package. **Save as copy** gives the result a new ID.
Only themes with no preset references and **Show in Preferences** off can be
replaced. Save a copy to edit a published theme.

The active preset styles sign-in and registration. Signed-in users can choose
their own appearance in **Preferences**. Review CSS before you preview or
publish it. A stylesheet can hide controls or make them misleading. Never
bundle secrets. The active preset and themes offered in Preferences have
public stylesheets and assets.

## Build a package manually

A `.vpt` is a ZIP file with `manifest.json` and `theme.css` at its root.
Start with just those two files. Add an optional `preview.png` thumbnail and
an `assets/` folder for images and fonts when you need them.

`manifest.json` selects the underlying layout. Pick `desktop`, `cloud` or
`studio` for `extends`. All five fields are required.

```json
{
    "name": "Lagoon",
    "author": "Alex",
    "version": "1.0.0",
    "format_version": 1,
    "extends": "desktop"
}
```

Use `theme.css` for regular CSS, including media queries, animations and
component styles. The browser applies it over the chosen layout. Normal
selector specificity applies.

```css
html[data-appearance="desktop"] {
    --canvas: #10191c;
    --surface: #192528;
    --raised: #233437;
    --ink: #eaf6f3;
    --primary: #176557;
    --primary-hover: #217765;
    --accent: #87e9cd;
    --focus: #92ecdc;
    --panel-radius: 20px;
    --control-radius: 12px;
}

html[data-appearance] [data-vp="instance-card"]:hover {
    border-color: var(--accent);
}
```

Run this from the directory containing both files. Zip the files directly
so the archive opens at the manifest.

```sh
zip -X ../lagoon.vpt manifest.json theme.css
```

### Adding images and fonts

Place your files under `assets/` and reference them relative to `theme.css`.
Paths are case sensitive. Both `assets/` and `./assets/` work in `url()`.

```css
@font-face {
    font-family: "Lagoon";
    src: url("assets/lagoon.woff2") format("woff2");
    font-display: swap;
}

html[data-appearance] [data-vp="auth-window"] {
    background: var(--surface) url("assets/waves.webp") center / cover;
    font-family: "Lagoon", system-ui, sans-serif;
}
```

To include both optional parts, run the following command. Leave out
`preview.png` if you have no thumbnail.

```sh
zip -X -r ../lagoon-full.vpt manifest.json theme.css assets preview.png
```

### Stable selectors

Use `[data-vp="…"]` to target the following elements. These names are the
theme interface. Internal class names and DOM nesting can change.

| Area | Values of `data-vp` |
| --- | --- |
| App shell | `panel`, `brand`, `navigation`, `header`, `header-actions`, `content` |
| Page | `page-header`, `page-actions`, `workspace-card` |
| Sign-in and recovery | `auth`, `auth-window`, `auth-panel`, `auth-logo` |
| Controls | `button`, `input`, `switch`, `dialog` |
| Instances | `instance-list`, `instance-card`, `instance`, `instance-header`, `instance-name`, `instance-actions` |
| Instance tools | `console`, `console-command`, `file-manager`, `allocation` |
| Administration | `admin-overview`, `inventory-row`, `theme-library` |

### Format limits

- Use a single ZIP32 archive with stored or deflated files, up to 10 MB
  on disk, 20 MB unpacked and 128 entries including directories.
- Use ASCII letters, numbers, underscores, dots and hyphens in names.
  Paths can be up to 200 bytes. Omit hidden files, links and encrypted entries.
- The manifest can contain up to 8,192 bytes. Name, author and version allow
  up to 64, 100 and 32 characters respectively.
- Write UTF-8 CSS up to 512,000 bytes. Use direct package URLs.
  External URLs, inline data URLs, `@import`, `image-set()`, scripts and SVG
  are unsupported. Import validates resource references and syntax boundaries.
  The browser handles individual CSS declarations.
- Bundle PNG, JPEG, WebP or WOFF2 assets up to 5 MB each. The optional
  `preview.png` can be up to 2 MB. Images can be up to 8,192 pixels on each
  side, 16 megapixels each and 40 megapixels combined. The importer checks
  WOFF2 headers. The browser validates the font when loading it.

## Preview, publish and recover

1. Choose **Import theme** in **Panel config** and select your package.
2. Choose **Preview** and browse the panel. This only changes your tab.
   Press Escape or reload to leave preview.
3. Choose **Use theme**, review the preset and select **Save and apply**.
   For a staged rollout, select the theme when editing an inactive preset
   and activate that preset later.
4. To revert, select **Built-in appearance** in the preset or activate your
   previous preset. Remove all preset references before deleting a theme.

If the UI is unusable, open `/admin/config?safe-theme=1` on your panel in
the address bar. This skips custom CSS in that tab through sign-in and
reloads. After fixing the preset, choose **Exit recovery mode** or open
`/admin/config?safe-theme=0`.

## How the API handles themes

The [vertex-theme crate](../crates/vertex-theme) reads the archive in memory.
The API stores the original package, normalized CSS and individual assets in
PostgreSQL in one transaction. Export returns the original bytes. See
[theme permissions](permissions.md#custom-themes) for access requirements.

| Method and path under `/v1/themes` | Purpose |
| --- | --- |
| `GET` | List imported packages |
| `POST` | Import one multipart file named `theme` |
| `POST /editor/open` | Open a local multipart `theme` for editing |
| `POST /editor/build` | Build and validate a downloadable archive. Each multipart field name is a package path |
| `POST /editor/preview` | Resolve CSS references from a multipart `theme` without storing anything |
| `GET /{id}/editor` | Open a stored package with its SHA-256 and publication or preset usage |
| `PUT /{id}/availability` | Set `user_selectable` with the numeric `revision` from the library. Reload on 409 |
| `PUT /{id}?expected_sha256=…` | Replace an unused theme with a multipart `theme`. A changed or referenced file returns 409 |
| `GET /{id}/thumbnail` | Fetch the optional thumbnail |
| `GET /{id}/preview` | Get a JSON array of CSS strings and `{"asset":"assets/…"}` references |
| `GET /{id}/preview/assets/{path}` | Fetch a private preview asset |
| `GET /{id}/download` | Export a package |
| `DELETE /{id}` | Remove a package with no preset references and clear its personal selections |
| `GET /{id}/theme.css` | Public stylesheet for an active or user-selectable theme |
| `GET /{id}/assets/{path}` | Public asset for an active or user-selectable theme |

Signed-in users can list approved packages with `GET /v1/me/themes` and
load their thumbnails with `GET /v1/me/themes/{id}/thumbnail`. Send one
choice to `PUT /v1/me/appearance` using `{"appearance":"cloud"}` for a built-in
layout, `{"theme_id":"123"}` for an approved package or `{"appearance":null}`
to follow the panel. The response and `GET /v1/me` include the saved
`appearance` and `theme_id`. The API derives the layout of a custom theme
from its manifest and clears both fields when the theme is hidden or deleted.

Set `theme_id` to a string ID when creating or updating a preset. The API
takes the appearance from the theme manifest. Send `null` to detach a theme,
or omit the field to preserve the saved choice on update. The public
`GET /v1/panel-config` response includes the active `theme_id` or `null`.

Preview resolves each asset through the administrator's session, creates
temporary browser URLs and releases them on exit. Published CSS uses relative
URLs so images and fonts resolve on the API host even when the panel runs on
a different origin.
