# Edit, upload and move files

The folder called Root depends on the selected file scope. Check it before editing a file with a familiar name.

## Find the right folder

Open **Files** and check the selector above the file list. If the primary application works in `/srv/api`, **Root** in that app means `/srv/api`. Switch to **Guest root** to browse from `/` instead.

Use the folder path to go back up. **Search this folder** filters the current directory only. Clear the search if a folder looks empty.

## Update a configuration file

1. Open the file’s **…** menu and choose **Download** to keep a copy.
2. Choose **Edit text**. The editor highlights recognized file types automatically. Make the change and select **Save changes** or press **⌘S** on Mac or **Ctrl+S** on Windows and Linux. If you only see **View text**, ask for write access.
3. Reopen the file to check it. If your app reads settings only at startup, [restart just the app](/help/power) and check its console.

## Upload or reorganize

Open the destination folder. Choose **Upload** to send a file from your device, or open **+ New** to create a file or folder. Check **Overwrite existing file** only if you intend to replace the current contents.

Use **Move or rename** for a new path or **Copy** to keep the original too. Turn on [Advanced features](/help/access) for **Permissions**, **Compress** and **Extract**.

> **Lost the connection during an upload?** Refresh the folder and check the destination and file size before repeating the transfer.

## Back up selected files

1. Keep the instance running. Stop the application first if it writes to these files so the copy stays consistent.
2. Open **Backups** and choose **Back up** on an empty slot. Each slot holds one archive. If there are no slots, ask an admin to add one.
3. Give the backup a name and choose the application or **Instance files**. The primary app starts with everything selected. Open a folder to uncheck files you want to skip, or use **Clear selection** to start over.
4. Choose **Create backup**. You can leave the page while it runs. If the archive is too large, choose **Try again** and skip files you can recreate, such as logs or caches.

**Download** saves a copy to your device. **Restore** puts the files in a new folder in the original file area. Open **Files** to review them before moving anything into place. Check file permissions before restarting the app. **Delete backup** frees the slot permanently and leaves the instance files alone.

Backups cover files only. Links, special files and other mounted filesystems are skipped. Check the completed backup for a skipped count.
