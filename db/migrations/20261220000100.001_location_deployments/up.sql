ALTER TABLE vnode_locations
    ADD COLUMN IF NOT EXISTS country_code VARCHAR(2) CHECK (country_code ~ '^[A-Z]{2}$'),
    ADD COLUMN IF NOT EXISTS city TEXT CHECK (char_length(city) BETWEEN 1 AND 100),
    ADD COLUMN IF NOT EXISTS region TEXT CHECK (char_length(region) BETWEEN 1 AND 100),
    ADD COLUMN IF NOT EXISTS latitude DOUBLE PRECISION CHECK (latitude BETWEEN -90 AND 90),
    ADD COLUMN IF NOT EXISTS longitude DOUBLE PRECISION CHECK (longitude BETWEEN -180 AND 180),
    ADD COLUMN IF NOT EXISTS timezone TEXT CHECK (char_length(timezone) BETWEEN 1 AND 100),
    ADD COLUMN IF NOT EXISTS provider TEXT CHECK (char_length(provider) BETWEEN 1 AND 100),
    ADD COLUMN IF NOT EXISTS datacenter TEXT CHECK (char_length(datacenter) BETWEEN 1 AND 100),
    ADD COLUMN IF NOT EXISTS is_public BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS accepts_deployments BOOLEAN NOT NULL DEFAULT TRUE,
    ADD COLUMN IF NOT EXISTS position INTEGER NOT NULL DEFAULT 0 CHECK (position >= 0);

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conrelid = 'vnode_locations'::regclass
            AND conname = 'vnode_locations_coordinate_pair'
    ) THEN
        ALTER TABLE vnode_locations ADD CONSTRAINT vnode_locations_coordinate_pair
            CHECK ((latitude IS NULL) = (longitude IS NULL));
    END IF;
END $$;

ALTER TABLE vnodes ADD COLUMN IF NOT EXISTS accepts_deployments BOOLEAN NOT NULL DEFAULT TRUE;

CREATE INDEX IF NOT EXISTS vnode_locations_display_order ON vnode_locations (position, id DESC);
CREATE INDEX IF NOT EXISTS vnodes_open_by_location ON vnodes (location_id)
    WHERE accepts_deployments AND NOT maintenance_mode;
