# Restart an app or instance

Use the controls at the top for the whole instance. Use the controls beside an application to restart only that process.

## Restart one application

1. Open **Applications**. If there are several apps, select the one you want to restart. Check that it's running.
2. Choose **Restart** and confirm. Clients using that app may disconnect briefly. Other processes in the instance can keep running.
3. Watch the application console for its ready message. If the process exits, check the last lines of output before trying again.

If the app is [set as primary](/help/applications), its controls can also appear beside the console on Overview.

## Restart the whole instance

Use the **Instance** controls at the top. **Stop** shuts down the guest. **Restart** waits for shutdown before starting it again. Warn anyone using other apps on the same machine first.

You can leave the page while an action is in progress. If you lose the connection, check the latest state before repeating it. If the guest stopped but didn’t start again, use **Start** once and check for errors.

## The instance won't shut down

Try **Stop** first. If it fails and the instance is still running, open
**Instance options (•••) → Force stop**. You need a separate permission for
this action. It cuts power even when the operating system is unresponsive.

> You could lose unsaved changes or corrupt files. Stopping an ephemeral
> instance permanently deletes it and its files.

If you intend to delete a permanent instance, wait for **Stopped**, then
choose **Delete instance** in the same menu.

## The instance is running but the app is down

Open **Applications**. If the app is stopped, start it there. If it exits again, [check the console and logs](/help/console). If it stays up but clients can’t reach it, [check the connection](/help/connection).

> **Kill** forces a process to exit and can interrupt writes. Give a normal stop time to finish first.

## Read resource usage

On **Overview**, compare **CPU**, **Memory** and **Disk** with their limits before restarting. Each CPU core adds 100% to the available capacity. A two-core instance reading 150% is using three quarters of its CPU allowance.

**Usage unavailable** means vNode has no measurement. A displayed limit alone can’t tell you how much space is left. For network traffic, the rate shows bytes per second and the total shows bytes transferred. To see which connection is busy, enable [Advanced features](/help/access) and open **Networking → Traffic by interface**.
