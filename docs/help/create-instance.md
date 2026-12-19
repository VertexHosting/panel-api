# Create or import an instance

Use Create for a new container or virtual machine. Import an existing guest when it already appears in the vNode inventory.

## Create a guest

1. Open [Instances](/admin/instances) in Administration and select **Create instance**. Choose a specific vNode or pick a location under **Automatic by location**.
2. Give the guest a name. Choose **Container** for a shared host kernel or **Virtual machine** for a separate guest kernel. Check the image and architecture.
3. If you’re using a [blueprint](/help/blueprints), review its suggested image, limits and variables. Confirm the CPU, memory and disk values. Disk limits can grow later.
4. Choose [networking](/help/networks). Review each suggested public port and turn on **Assign on creation** only for the ones you want. Check the guest ports against the app configuration.
5. If you picked a location, select **Review placement**. Check the vNode and any public addresses, then select **Confirm and create**. For a specific vNode, select **Create instance**.
6. A blueprint starts the guest automatically. Open **Provisioning** to check the installer separately.

## How vPanel picks a host

vPanel looks for a healthy host in your location with enough free CPU, memory,
disk and network capacity. The lowest [adjusted load](/help/vnodes) wins.
If the proposed host or ports become unavailable while you review them,
review again to get a new suggestion.

Automatic placement supports private IPv4 or an isolated guest. Choose a
specific vNode to configure a bridge or IPv6. If locations are missing, check
that your role can view locations and vNode reports.

## Give someone access

In the instance **Overview**, find **Assigned to** and choose **Change access**. Choose **User** or **Workspace**, search, select the intended destination and confirm. Only one destination applies at a time.

A workspace owner gets full guest access. Its members get their workspace permissions. An unassigned guest stays in Administration.

> **Before transferring ownership**, check existing files, processes and credentials. Reassigning the instance does not remove a previous owner’s access inside the guest. Prepare a clean guest when moving between unrelated customers.

## Recover after a timeout

Check [Instances](/admin/instances) and **vNodes → Instances → vNode inventory** before trying again. If the guest exists on the host and has no panel registration, choose **Import into panel**, enter a display name and select **Import**. If it already has a registration, open it and [check provisioning](/help/provisioning).

## Change limits or retire a guest

Choose **Overview → Edit limits**. Enter the desired total for each limit you want to change. To grow a 10 GiB disk to 15 GiB, enter `15360` MiB. Lowering memory can stop processes. Changing CPU limits replaces existing CPU pinning.

Save the files you need and stop the instance. Open **Instance options** (•••) and choose **Delete instance** to remove the guest. Use **Remove stale registration** only if vNode confirms the guest is already missing. If the host is offline, restore the connection first.
