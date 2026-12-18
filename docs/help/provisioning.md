# Diagnose a failed installation

A guest can be running even when setup failed. Check the installer output before deciding whether to rerun it.

## Locate the first failure

1. Open the instance and choose **Provisioning**. Viewing installer output and running a reinstall require separate permissions.
2. Read the state, stage and message. While the job is queued or running, let it finish. If output is truncated, you’re seeing only the recent lines.
3. Find the earliest relevant error. A later “file not found” may follow a failed download several lines earlier.

## Match the symptom

- **Missing file** — Compare the path in the script with the archive entry, including capital letters. Check that the installer asset is selected under **Installation**. A file check before a download can also be intentional.
- **Download failed** — Check that the guest has a network, can resolve the download host and has enough disk space. Look for an error response from the source.
- **Installer finished but no app appeared** — Check whether the package defines a managed application. Compare the executable and working directory with the files actually installed.
- **App starts but nobody can connect** — Compare its listener with the [assigned guest port](/help/allocations).

## Rerun setup in place

Save a copy of important files first. Open **Provisioning → Reinstall**, select a trusted package, review its variables and confirm the instance name. Use **Run installer** and check the new output before starting another operation.

Leave **Replace existing menus** off to keep your edits. Turn it on and confirm any replacements to import the package's menus after setup succeeds. If setup fails or someone edits the affected menus while it runs, vPanel keeps the existing menus. You can [import menus separately](/help/blueprints) once setup is complete.

> **Reinstall runs the script as root.** It starts the existing guest, stops the managed app and may overwrite files. The existing image and allocations stay in place. Check the guest port again if the new version uses a different one.
