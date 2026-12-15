CREATE TABLE IF NOT EXISTS vpanel_config (
    id BIGINT PRIMARY KEY,
    name TEXT NOT NULL CHECK (length(btrim(name)) BETWEEN 1 AND 64 AND name !~ '[[:cntrl:]]'),
    panel_name TEXT NOT NULL CHECK (length(btrim(panel_name)) BETWEEN 1 AND 48 AND panel_name !~ '[[:cntrl:]]'),
    registration_enabled BOOLEAN NOT NULL DEFAULT TRUE,
    active BOOLEAN NOT NULL DEFAULT FALSE,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

-- Replaying the original migration upgrades existing presets in place.
ALTER TABLE vpanel_config ADD COLUMN IF NOT EXISTS appearance TEXT NOT NULL DEFAULT 'desktop'
    CHECK (appearance IN ('desktop', 'cloud', 'studio'));

CREATE UNIQUE INDEX IF NOT EXISTS vpanel_config_name ON vpanel_config (lower(btrim(name)));
CREATE UNIQUE INDEX IF NOT EXISTS vpanel_config_active ON vpanel_config (active) WHERE active;
