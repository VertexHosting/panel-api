CREATE TABLE IF NOT EXISTS themes (
    id BIGINT PRIMARY KEY,
    name TEXT NOT NULL,
    author TEXT NOT NULL,
    version TEXT NOT NULL,
    appearance TEXT NOT NULL CHECK (appearance IN ('desktop', 'cloud', 'studio')),
    filename TEXT NOT NULL,
    package BYTEA NOT NULL CHECK (octet_length(package) BETWEEN 1 AND 10000000),
    stylesheet TEXT NOT NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (id, appearance)
);

CREATE TABLE IF NOT EXISTS theme_assets (
    theme_id BIGINT NOT NULL REFERENCES themes(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    mime TEXT NOT NULL CHECK (mime IN ('image/png','image/webp','image/jpeg','font/woff2')),
    content BYTEA NOT NULL CHECK (octet_length(content) BETWEEN 1 AND 5000000),
    PRIMARY KEY (theme_id, path)
);

ALTER TABLE vpanel_config ADD COLUMN IF NOT EXISTS theme_id BIGINT;

-- A preset always falls back to the same layout the theme was built for.
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_constraint
        WHERE conrelid = 'vpanel_config'::regclass AND conname = 'vpanel_config_theme'
    ) THEN
        ALTER TABLE vpanel_config ADD CONSTRAINT vpanel_config_theme
            FOREIGN KEY (theme_id, appearance) REFERENCES themes(id, appearance) ON DELETE RESTRICT;
    END IF;
END;
$$;
