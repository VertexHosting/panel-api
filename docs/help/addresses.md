# Find the address to connect to

Copy the public address for the application you want. It includes the port that clients should use.

## Copy the right address

1. Open your instance and find **Connection** on **Overview**. Choose an address to copy it.
2. Open **Networking → Allocations** for the full list. Check the name, protocol and **Guest destination** to tell similar entries apart.
3. If the client asks for a host and port separately, enter them in separate fields. If it asks for one address, paste the complete value.

## Read an allocation

Suppose your team runs an API on port `8080`. Its public port is `4430`. A request takes this path.

- **Client** connects to `api.example.com:4430`.
- **vNode** forwards the connection to the assigned instance.
- **Application** accepts the request on guest port `8080`.

The public and guest ports can differ. The app should listen on the guest port. People outside the instance use the public one.

## Recognize IPv6

In `[2001:db8::20]:4430`, the brackets group the IPv6 address so you can see where the port starts. The equivalent IPv4 example is `192.0.2.20:4430`. If your network lacks IPv6, look for a separate IPv4 allocation.

> **No public ports assigned** means there’s no published forward to copy. Ask an administrator for one and include the app’s guest port and protocol. An interface address alone doesn’t tell you whether it’s reachable from outside.

If a published address still doesn’t work, [check why the connection fails](/help/connection).

## Try a port mapping

Change the public port and watch which address your client uses. Then change the guest port and watch where vNode sends the traffic. This example only runs in your browser.
