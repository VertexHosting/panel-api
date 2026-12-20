-- Keep the original archive for export and the validated files for individual reads.
CREATE TABLE IF NOT EXISTS extensions (
    id BIGINT PRIMARY KEY,
    slug TEXT NOT NULL UNIQUE,
    revision BIGINT NOT NULL,
    manifest JSONB NOT NULL CHECK (manifest->>'id' = slug),
    package BYTEA NOT NULL CHECK (octet_length(package) BETWEEN 1 AND 10000000),
    sha256 TEXT NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
    enabled BOOLEAN NOT NULL DEFAULT FALSE,
    all_users BOOLEAN NOT NULL DEFAULT FALSE,
    api_url TEXT,
    secret_hash BYTEA CHECK (octet_length(secret_hash) = 32),
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    CHECK (secret_hash IS NULL OR api_url IS NOT NULL),
    CHECK (NOT enabled OR api_url IS NULL OR secret_hash IS NOT NULL)
);

CREATE TABLE IF NOT EXISTS extension_assets (
    extension_id BIGINT NOT NULL REFERENCES extensions(id) ON DELETE CASCADE,
    path TEXT NOT NULL,
    content BYTEA NOT NULL CHECK (octet_length(content) <= 10000000),
    PRIMARY KEY (extension_id, path)
);

CREATE TABLE IF NOT EXISTS extension_users (
    extension_id BIGINT NOT NULL REFERENCES extensions(id) ON DELETE CASCADE,
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    PRIMARY KEY (extension_id, user_id)
);

-- A frame can fetch files. A code can only be redeemed once by its own backend.
CREATE TABLE IF NOT EXISTS extension_tickets (
    token_hash BYTEA PRIMARY KEY CHECK (octet_length(token_hash) = 32),
    kind TEXT NOT NULL CHECK (kind IN ('frame', 'code')),
    extension_id BIGINT NOT NULL REFERENCES extensions(id) ON DELETE CASCADE,
    session_id BIGINT NOT NULL REFERENCES session_tokens(id) ON DELETE CASCADE,
    instance_id BIGINT REFERENCES instances(id) ON DELETE CASCADE,
    expires_at TIMESTAMPTZ NOT NULL
);
CREATE INDEX IF NOT EXISTS extension_ticket_expiry ON extension_tickets(expires_at);
CREATE INDEX IF NOT EXISTS extension_ticket_session ON extension_tickets(session_id);
CREATE INDEX IF NOT EXISTS extension_ticket_extension ON extension_tickets(extension_id);
CREATE INDEX IF NOT EXISTS extension_ticket_instance ON extension_tickets(instance_id) WHERE instance_id IS NOT NULL;
