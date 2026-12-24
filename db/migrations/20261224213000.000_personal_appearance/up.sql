ALTER TABLE themes
    ADD COLUMN user_selectable BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN revision INTEGER NOT NULL DEFAULT 1;

-- Both null follows the panel. A layout alone selects a built-in appearance.
-- Deleting a custom theme must clear its layout too.
ALTER TABLE users
    ADD COLUMN appearance TEXT CHECK (appearance IN ('desktop', 'cloud', 'studio')),
    ADD COLUMN theme_id BIGINT,
    ADD CONSTRAINT users_theme_layout CHECK (theme_id IS NULL OR appearance IS NOT NULL),
    ADD CONSTRAINT users_theme FOREIGN KEY (theme_id, appearance)
        REFERENCES themes(id, appearance) ON DELETE SET NULL;

CREATE INDEX users_personal_theme ON users(theme_id) WHERE theme_id IS NOT NULL;
