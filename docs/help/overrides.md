# Give access to just one instance

Workspace permissions apply to current and future instances. An override changes one member’s access on one instance. Their panel roles must also allow the action, even when you select **Allow**.

## Let someone monitor a single machine

Suppose Alex needs to see CPU and memory on `api-01`, but shouldn’t see your other instances.

1. [Invite Alex](/help/sharing) with **Clear all** and wait for acceptance. For an existing member, review **Edit permissions** first. Removing a workspace grant affects other instances too.
2. Open **Members**, find Alex and choose **… → Instance overrides**.
3. Select `api-01`. Set **View instances** and **Read live metrics** to **Allow**. Leave other permissions on **Inherit** if Alex has no workspace grants.
4. Save the changes. Alex can now open that instance and see its readings. Check any other existing overrides if Alex can see more than expected.

## What each choice means

- **Inherit** follows the workspace permission, including future changes.
- **Allow** grants that action on this instance.
- **Deny** removes that action here even if the workspace grants it. Denying **View instances** hides the machine entirely.

Use **Reset all** and save to return to inherited permissions for the selected instance.

## Why an option is unavailable

Only managers with the relevant access can change another member’s permissions. They can delegate only permissions they hold across the workspace. Some actions depend on others, such as reading files before writing them.

> **Review outstanding invitations.** Changing a member’s permissions or overrides cancels pending invitations they sent in that workspace.
