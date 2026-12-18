# Create or import an instance

Use Create for a new container or virtual machine. Import an existing guest when it already appears in the vNode inventory.

## Create a guest

1. Open [Instances](/admin/instances) in Administration and select **Create instance**. Choose a vNode with enough memory and storage.
2. Give the guest a name. Choose **Container** for a shared host kernel or **Virtual machine** for a separate guest kernel. Check the image and architecture.
3. If you’re using a [blueprint](/help/blueprints), review its suggested image, limits and variables. Confirm the CPU, memory and disk values. Disk limits can grow later.
4. Choose [networking](/help/networks). Review each suggested public port and turn on **Assign on creation** only for the ones you want. Check the guest ports against the app configuration.
5. Submit and wait for creation. A blueprint starts the guest automatically. Open **Provisioning** to check the installer separately.

## Give someone access

In the instance **Overview**, find **Assigned to** and choose **Change access**. Choose **User** or **Workspace**, search, select the intended destination and confirm. Only one destination applies at a time.

A workspace owner gets full guest access. Its members get their workspace permissions. An unassigned guest stays in Administration.

> **Before transferring ownership**, check existing files, processes and credentials. Reassigning the instance does not remove a previous owner’s access inside the guest. Prepare a clean guest when moving between unrelated customers.

## Recover after a timeout

Check [Instances](/admin/instances) and **vNodes → Instances → vNode inventory** before trying again. If the guest exists on the host and has no panel registration, choose **Import into panel**, enter a display name and select **Import**. If it already has a registration, open it and [check provisioning](/help/provisioning).

## Change limits or retire a guest

Choose **Overview → Edit limits**. Enter the desired total for each limit you want to change. To grow a 10 GiB disk to 15 GiB, enter `15360` MiB. Lowering memory can stop processes. Changing CPU limits replaces existing CPU pinning.

Save the files you need and stop the instance. Open **Instance options** (•••) and choose **Delete instance** to remove the guest. Use **Remove stale registration** only if vNode confirms the guest is already missing. If the host is offline, restore the connection first.
