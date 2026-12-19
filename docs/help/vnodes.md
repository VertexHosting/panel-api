# Register and check a vNode

A vNode runs instances on a host. Registering it connects vPanel to an existing vNode installation.

## Add a host

1. Open [Locations](/admin/locations) and choose **New vNode location** if needed. Use a descriptive name and a short name such as `eu-west`. The color helps distinguish locations in the panel.
2. Open [vNodes](/admin/vnodes) and choose **Register vNode**. Select the location and enter the API endpoint reachable from the vPanel API, including its `/v1` path.
3. Enter the vNode API key without a `Bearer` prefix. Save, open the registration and check **System** or **Health**.

## Show customers a location

Open the location and choose **Edit details**. Under **Geography**, add a
country code and city so customers can filter by place. **Display settings**
controls the order, with lower numbers first. Choose **List publicly** to
include the location in the public directory. Anyone can see both names,
geography and availability. Leave coordinates empty or use a city center
if you want to keep the building private. **Internal details** stay private.

## Pause new deployments

Turn off **Accept new deployments** under **Edit details** on one vNode or
an entire location. Existing customers can still use their instances.
Reopening a location keeps individually paused vNodes paused.

The instance picker marks a location **No eligible vNodes** when every host
is paused or in maintenance, or the location is empty. **Review placement**
checks whether a host can handle your specific request.

## Read the health checks

- **HTTP ping** tells you whether the public endpoint answered. **Authenticated API** checks whether the panel can actually read host data.
- **Unauthorized** means the key was rejected. Verify the endpoint and key belong to the same host before using **Edit connection**.
- **Degraded** means some checks or readings are missing. Check **Incus inventory** and **Storage pool** individually.
- **Offline** points to connectivity. Check the hostname, port and network path from the panel API. **Stale** means the sample is old or the clocks disagree. Try **Refresh now** and check the host clock.

## Check capacity before placing an instance

Compare **vNode load** on the vNodes list or the **System** tab. Lower scores
give a node higher priority for new instances. Check **Instance capacity** to
make sure the instance fits. A dash means there’s no reliable reading yet.

vNode counts allocations for running and stopped instances, up to 100% of
each resource.

- **CPU** starts with smoothed usage so brief spikes have less effect.
  If the allocated share is higher, vNode adds a quarter of the difference.
  With all eight cores allocated and 12% sustained usage, CPU scores 34%.
  The free core estimate still counts the full allocations.
- **Memory and disk** each use the higher of actual usage and the share
  allocated to instances.

The highest of the three percentages contributes 70% of the raw score.
Their average contributes the other 30%. This gives more weight to whichever
resource is closest to running out.

Under **Details → Edit details**, drag **Load offset** or type a value.
With a raw score of 40, an offset of −15 lowers the displayed score to 25
and favors this node. An offset of +15 raises it to 55 and favors other nodes.
The result stays between 0 and 100. Click **0** to reset the offset.
Existing instances and resource limits stay the same.

The load graph uses the current offset. Check history keeps the raw readings.
During maintenance, placement pauses and the dashboard shows raw load.

Look at storage pool usage first. A configured disk limit is a ceiling. It doesn’t tell you how many bytes the guest has written. Missing measurements are unknown, even when the displayed limit is small.

Use **Download report** on System for a snapshot of the available readings. Under **Instances**, compare the vNode inventory with the instances already managed in the panel.

> **Maintenance** limits customer access while you work on the host. It doesn’t shut down the applications for you. Coordinate any downtime before changing a connection.
