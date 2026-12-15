# Register and check a vNode

A vNode runs instances on a host. Registering it connects vPanel to an existing vNode installation.

## Add a host

1. Open [Locations](/admin/locations) and choose **New vNode location** if needed. Use a descriptive name and a short name such as `eu-west`. The colour helps distinguish locations in the panel.
2. Open [vNodes](/admin/vnodes) and choose **Register vNode**. Select the location and enter the API endpoint reachable from the vPanel API, including its `/v1` path.
3. Enter the vNode API key without a `Bearer` prefix. Save, open the registration and check **System** or **Health**.

## Read the health checks

- **HTTP ping** tells you whether the public endpoint answered. **Authenticated API** checks whether the panel can actually read host data.
- **Unauthorized** means the key was rejected. Verify the endpoint and key belong to the same host before using **Edit connection**.
- **Degraded** means some checks or readings are missing. Check **Incus inventory** and **Storage pool** individually.
- **Offline** points to connectivity. Check the hostname, port and network path from the panel API. **Stale** means the sample is old or the clocks disagree. Try **Refresh now** and check the host clock.

## Check capacity before placing an instance

Look at storage pool usage first. A configured disk limit is a ceiling. It doesn’t tell you how many bytes the guest has written. Missing measurements are unknown, even when the displayed limit is small.

Use **Download report** on System for a snapshot of the available readings. Under **Instances**, compare the vNode inventory with the instances already managed in the panel.

> **Maintenance** limits customer access while you work on the host. It doesn’t shut down the applications for you. Coordinate any downtime before changing a connection.
