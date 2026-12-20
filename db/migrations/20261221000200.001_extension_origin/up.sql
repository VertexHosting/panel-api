ALTER TABLE panel_settings
    ADD COLUMN IF NOT EXISTS extension_origin TEXT
    CHECK (length(extension_origin) BETWEEN 1 AND 2048);
