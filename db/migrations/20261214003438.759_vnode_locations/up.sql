CREATE TABLE IF NOT EXISTS vnode_locations (
    id BIGINT PRIMARY KEY,

    label TEXT NOT NULL CHECK (length(label) BETWEEN 2 AND 100),
    description TEXT CHECK (length(description) BETWEEN 1 AND 5000),
    color_hex TEXT CHECK (color_hex ~ '^[0-9A-Fa-f]{6}$'),

    slug TEXT NOT NULL UNIQUE
        CHECK (length(slug) BETWEEN 2 AND 64)
        CHECK (slug ~ '^[a-z0-9]+(-[a-z0-9]+)*$'),

    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_by BIGINT REFERENCES users(id) ON DELETE SET NULL
);