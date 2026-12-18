# Build and edit a blueprint

A Vertex Blueprint Package (.vbp) describes how to set up an application. It contains a Blueprint.toml manifest and any bundled scripts or resources.

## Start a package

1. Open [Blueprints](/admin/blueprints) and choose [Open package editor](/admin/blueprints/editor). Start with a blank package, choose **Open file** for a local package or use the pencil on a library entry.
2. In **Package**, enter a name, a dotted identifier such as `com.example.api`, a version and a filename ending in `.vbp`. Add an image or resource suggestions if needed.
3. In **Application**, describe the process. Use **Installation** for setup work such as putting the executable in place. A package needs an application or installer, and can include both.
4. Add text or binary files under **Files**. Choose a script under `Scripts/` and select the assets it needs in **Installation**. Add icon and README files under `Resources/`.
5. Choose **Validate**. vPanel builds and checks the archive without running the script. It can catch a missing referenced file, but it can’t tell whether an external download will succeed.

## Make the package reusable

Under **Variables**, add a key such as `PORT` with type **Integer** and a default of `8080`. Reference `${PORT}` in the application arguments. Under **Ports**, declare the matching guest port and protocol.

If you change the variable during deployment, check the guest port too. Each declaration suggests an allocation. The person creating the instance decides which ones to assign.

## Include a custom menu

1. In the package editor, open **Menus → New menu**. Choose **Instance**, name the menu **System** and choose **Create menu**.
2. Choose **Add item → Read-only text** and enter **Kernel release** as the name.
3. Keep **Create a new script** selected. Enter `Scripts/Kernel.sh` as the path and `uname -r` as the shell script. Choose **Add item**.
4. Choose **Validate** to check the package. Previews never run scripts. Use the options beside a menu or item to edit, reorder or remove it.

Leave the path blank to generate a filename under `Scripts/Menus/`. You can also choose an existing script. **Make a copy** lets you change a shared script for one item. Editing the original in **Files** changes all linked items. Removing an item leaves its file in the package.

The editor writes these entries in **Blueprint.toml** automatically.

```toml
[[menus]]
scope = "instance"
name = "System"

[[menus.items]]
type = "readonly"
name = "Kernel release"
script = "Scripts/Kernel.sh"
```

After creating the instance, open **Menus**. If there are multiple menus, select **System**. vPanel runs the getter inside the guest and shows the result. Choose **Edit** to add or reorder items. Reinstalling preserves your changes by default.

## Import menus after installation

Open **Menus → Import menus**. Choose the same `.vbp` file you installed or select it from the library. Review the menu names and confirm any replacements. vPanel imports the controls and scripts without restarting the instance or running the installer again.

An application-only package replaces menus for the blueprint app. An instance-only package replaces instance menus. A package with both replaces both. Local edits in the affected menus are lost. Other applications keep their menus.

Only import packages you trust. Scripts can run as root inside the guest, and any helper files they use must already be installed.

## Add a switch

Choose **Application** as the menu scope and **Switch** as the item type. A single script handles reading and saving. This example stores a flag in the application's working directory. Review scripts before sharing a menu. Even opening an installed menu runs its getters as guest root.

```sh
case "$1" in
    get)
        if [ -f .enabled ]; then echo true; else echo false; fi
        ;;
    set)
        case "$2" in
            true) touch .enabled ;;
            false) rm -f .enabled ;;
            *) exit 1 ;;
        esac
        ;;
    *) exit 1 ;;
esac
```

Your application needs to use that flag for it to have an effect. For an existing setting, have the script read and update the application's own configuration instead. Buttons receive `run` as their first argument and only execute when clicked.

## Choose how to save

- **Download** saves a local package. **Save to library** stores the complete archive up to 10 MB.
- **Save as copy** creates a new entry with its own ID, even with the same identifier and version.
- **Replace original** is in the save menu for authorized editors. Type the original filename to confirm. If another editor changed it first, download your draft and reopen the saved version before merging changes.

Replacing a package affects future installations. Existing instances keep their current files.

> **Drafts live in this tab.** Download a copy before leaving. Edit **Blueprint.toml** directly if you need to preserve comments and formatting. Keep credentials out of shared packages.
