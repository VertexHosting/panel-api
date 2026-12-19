DROP INDEX IF EXISTS vnodes_open_by_location;
DROP INDEX IF EXISTS vnode_locations_display_order;
ALTER TABLE vnodes DROP COLUMN IF EXISTS accepts_deployments;
ALTER TABLE vnode_locations
    DROP CONSTRAINT IF EXISTS vnode_locations_coordinate_pair,
    DROP COLUMN IF EXISTS country_code,
    DROP COLUMN IF EXISTS city,
    DROP COLUMN IF EXISTS region,
    DROP COLUMN IF EXISTS latitude,
    DROP COLUMN IF EXISTS longitude,
    DROP COLUMN IF EXISTS timezone,
    DROP COLUMN IF EXISTS provider,
    DROP COLUMN IF EXISTS datacenter,
    DROP COLUMN IF EXISTS is_public,
    DROP COLUMN IF EXISTS accepts_deployments,
    DROP COLUMN IF EXISTS position;
