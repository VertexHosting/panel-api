# Find a missing button or tab

Three things affect which controls appear. Check your view, browser preferences and permissions in that order.

## Check the view

Open the instance in the workspace that owns it. If you see **View as admin** or **View in workspace**, those links open the same instance with a different set of permissions. You stay signed in as yourself.

## Show advanced controls

1. Open **Instance options** (the three dots beside the power controls).
2. Turn on **Advanced features**. You can also use [Preferences](/preferences) in **Account settings**.
3. Check **Shell & logs**, expand **vNode Agent** under **Applications**, or look for extra file actions. Each still needs permission.

This choice is saved for your account in this browser. Check it again on a different device or in a private window. **Reduce motion** is also available in Preferences.

## Ask for the right permission

Your panel roles determine what you can do on your own instances. On a shared instance, you also need permission from the workspace. A workspace owner can check your member permissions and overrides.

- A stopped instance shows **Start**. A running instance shows **Stop** and **Restart**. Restarting requires both permissions.
- A live app console needs **View apps and environment** and **Use application consoles**. Starting the app also needs **Control processes**.
- To edit a file you need both **Read and download files** and **Write and delete files**.
- **View networking** lets you see and copy connection addresses. A panel admin manages public ports.

If a control is missing on just one machine, ask the workspace owner to check its [instance overrides](/help/overrides).

> **Maintenance** temporarily limits access to the instance. Changing your preferences won’t restore it. Check with the person who manages the host.
