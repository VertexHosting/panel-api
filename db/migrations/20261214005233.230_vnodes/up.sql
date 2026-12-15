CREATE TABLE IF NOT EXISTS vnodes (
    id BIGINT PRIMARY KEY,
    location_id BIGINT NOT NULL
        REFERENCES vnode_locations(id) ON DELETE RESTRICT,

    label TEXT NOT NULL CHECK (length(label) BETWEEN 2 AND 100),
    description TEXT CHECK (length(description) BETWEEN 1 AND 5000),

    endpoint TEXT NOT NULL UNIQUE,
    api_token_encrypted BYTEA NOT NULL,

    maintenance_mode BOOL NOT NULL DEFAULT FALSE,

    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_by BIGINT REFERENCES users(id) ON DELETE SET NULL
);