# Publish a port with an allocation

First make a port available on a vNode. Then assign it to the application’s actual listening port inside the guest.

## Create available ports

1. Open [vNodes](/admin/vnodes), select the host and choose **Allocations → Add allocations**.
2. Pick the same managed bridge as the guest and the matching address family. Select **TCP** or **UDP**. They have separate pools even when the numbers match.
3. Enter the **Listen address** configured on the host that receives the traffic. Enter ports such as `4430, 9000-9005`. Reserve any numbers that should stay out of circulation.
4. Save the pool. Filter by **Free** to find ports vNode can assign.

## Connect a free port to an app

Choose **Assign** beside a free port. Pick the instance and interface, give the forward a name and enter the **Guest port**. If clients connect on `4430` and the app listens on `8080`, enter `8080` here.

If the instance is missing, check its [network interface](/help/networks). It needs a static address on the same bridge and in the same address family. A forward for IPv6 needs an IPv6 destination.

## When another machine owns the public IP

Suppose an upstream router forwards `203.0.113.10:4430` to `10.0.0.3:4430` on the vNode. Use `10.0.0.3` as the listen address. In **IP aliases**, map it to `203.0.113.10` so customers copy the public address.

The alias changes the displayed host for forwards using that listen IP. The port stays the same. Configure upstream forwarding and any firewall policies separately. Check the result using the [connection checklist](/help/connection).

## Manage an existing allocation

Select the pool name to inspect it. **Reserved** ports were set aside. **Unavailable** ports may already be in use elsewhere on the host. Stopping an instance keeps its assignments.

Choose **Edit** to add ports, remove unused ports or change reservations. For example, if `9002` is assigned, you can expand `9000-9005` to `9000-9010` or narrow it to `9002-9005`. Keep `9002` in the range and out of reservations.

Release all assignments before changing the bridge, listen address or protocol, or deleting the pool.

Use **… → Rename** for a display label. Traffic and the original identifier used by applications stay unchanged.

> **Release** disconnects clients and removes the entire named forward. If it covers a range, releasing one row removes every port in that range.
