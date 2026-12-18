CREATE TABLE IF NOT EXISTS instance_menus (
    id BIGINT PRIMARY KEY,
    instance_id BIGINT NOT NULL REFERENCES instances(id) ON DELETE CASCADE,
    application_id TEXT CHECK (application_id ~ '^[0-9a-f]{32}$'),

    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 50),
    description TEXT CHECK (length(description) <= 2048),
    position INT NOT NULL CHECK (position >= 0),

    created_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW()
);