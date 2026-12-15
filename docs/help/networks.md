# Connect an instance to a network

A bridge connects guest interfaces. An IP pool supplies addresses. A port pool supplies ports you can forward to a guest.

## Follow one packet

Think of the **bridge** as a virtual switch. A guest connects through an **interface**, often named `eth0`. That interface can have an IPv6 address, an IPv4 address or both.

An **IP pool** is a set of addresses available on that bridge. Each attached instance can have its own address from the same pool. A **port pool** is separate. It lets multiple guests share one listening address by using different public ports.

## Choose a network during creation

- **Managed interface** lets you select an active vNode bridge and reserve addresses. vPanel prefers an available IPv6 pool. Select an IPv4 pool too when you need both families.
- **Automatic · vNode private IPv4** uses the default private network. This is the fallback when there’s no suitable IPv6 pool.
- **No network** leaves the instance isolated. An installer that fetches packages will need a working network.

## Prepare a bridge and pool

1. Open [vNodes](/admin/vnodes), select the host and open **Networking**. Check **Networks** and **IP pools** before creating anything.
2. Use **Create** to add a managed network if needed. Choose a subnet appropriate for that host. Keep any static pool clear of the bridge address, DHCP range and other reservations.
3. Create an IP pool on that bridge. For an existing guest, open **Networking → Attach interface**, choose the bridge and select a pool. Leave **Requested address** blank to let the pool choose.
4. Check the resulting interface and address. To make an app reachable through a shared address, [assign an allocation](/help/allocations).

## Read the bridge summary

For `10.189.112.1/20`, the address before the slash belongs to the bridge. The suffix describes the network size. **DHCP** shows the range used for automatic leases. **NAT** lets a private guest share an outside address for outgoing traffic. Incoming connections still need a working route to the app.

> Guests on a shared bridge may be able to reach each other. Check the host’s isolation policy before connecting unrelated customers to the same network.

## Check a pending change

Select a network or pool by name to inspect its state and assignments. Refresh after a timeout before submitting the same change again. **Reconcile** asks vNode to reapply pending bridge, interface and forwarding changes. This can interrupt existing connections. Check the states again when it finishes.
