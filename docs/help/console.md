# Use the console and read logs

The application console talks to one running program. The guest terminal gives you a shell inside the instance.

## Send input to an app

1. Open **Overview** for the primary app or choose another app in **Applications**.
2. Check the app name and state. If the instance is stopped, start it before connecting.
3. Enter a command the application understands and press **Enter**. Some programs only print output and ignore input.

Disconnecting the console leaves the process running. Use the app’s **Stop** control to shut it down.

## Inspect the guest

Enable [Advanced features](/help/access) and open **Shell & logs**. The tools you see depend on your permissions.

- **Terminal** opens an interactive guest shell. Use it when you need several commands in the same session.
- **Run command** runs a single shell command and shows its output and exit code.
- **Follow log** reads a file. Enter the path inside the guest, choose how many existing lines to show and select **Follow**.

## A console stays blank

Check that the right app is selected and still running. Look for an exit code under **Applications**. If the program writes to a file, use **Follow log** with the path from its configuration. If the agent is unavailable for all apps, check **Applications → vNode Agent** or contact the owner.

> **Terminal access can give you root inside the guest.** Check which instance you opened before making changes. Remove secrets before sharing logs.
