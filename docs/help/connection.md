# Why can’t I connect?

Check the instance, the app and then the public address. Each one can work while the next one fails.

## The instance is running

Open **Applications** and select the app. A running guest can still have a stopped process. Check its state and the last lines in the [application console](/help/console). Look for a listening address, port and any startup error.

## The app works inside the guest

1. Open **Networking → Allocations**. Compare **Guest destination** with the port the app reported. A forward to `8080` won’t reach an app listening on `8000`.
2. Check the protocol. A TCP allocation doesn’t carry UDP traffic on the same number.
3. Check where the app listens. An app bound only to `127.0.0.1` or `::1` accepts connections from inside that guest. A forward needs the app to accept traffic on the destination interface.
4. Retry with the [public address](/help/addresses). An IPv4-only connection can’t reach an IPv6-only address directly. Check whether your VPN changes which networks you can reach.

## It still fails from outside

**Connection refused** can mean nothing is listening at the destination. **Timed out** can mean the connection never reached the app or the reply never made it back. Neither message identifies the exact cause by itself.

An **applied** allocation means vNode applied its forward. A separate router, tunnel or firewall can still block the path.

> **When asking for help**, include the instance name, public address, protocol, guest port, exact error and time of the attempt. Tell the admin whether it worked inside the guest. Leave passwords, API keys and session tokens out.
