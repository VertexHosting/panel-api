-- One draft per session, served by any asset replica. Previews never appear in the registry.
CREATE TABLE IF NOT EXISTS extension_preview_assets (
    session_id BIGINT NOT NULL REFERENCES session_tokens(id) ON DELETE CASCADE,
    token_hash BYTEA NOT NULL CHECK (octet_length(token_hash) = 32),
    path TEXT NOT NULL,
    content BYTEA NOT NULL CHECK (octet_length(content) <= 10000000),
    expires_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (session_id, path),
    UNIQUE (token_hash, path)
);
CREATE INDEX IF NOT EXISTS extension_preview_expiry ON extension_preview_assets(expires_at);
