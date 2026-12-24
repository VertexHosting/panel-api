CREATE TABLE IF NOT EXISTS webhooks (
    id BIGINT PRIMARY KEY,

    name TEXT NOT NULL CHECK (length(name) BETWEEN 1 AND 300),
    description TEXT CHECK (length(description) <= 5000),
    enabled BOOL NOT NULL DEFAULT TRUE,

    url TEXT NOT NULL,
    signing_secret_encrypted BYTEA NOT NULL,

    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_by BIGINT REFERENCES users(id) ON DELETE SET NULL
);
