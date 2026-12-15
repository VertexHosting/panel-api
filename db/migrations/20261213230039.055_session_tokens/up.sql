CREATE TABLE IF NOT EXISTS session_tokens (
    id BIGINT PRIMARY KEY,
    token_hash BYTEA NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    user_id BIGINT NOT NULL REFERENCES users(id) ON DELETE CASCADE,

    created_from_ip INET,
    created_from_user_agent TEXT,

    last_used_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expires_at TIMESTAMPTZ NOT NULL DEFAULT (NOW() + INTERVAL '7 days'),

    CHECK (expires_at > created_at)
);

CREATE INDEX IF NOT EXISTS session_tokens_user_id_idx ON session_tokens (user_id);
CREATE INDEX IF NOT EXISTS session_tokens_expires_at_idx ON session_tokens (expires_at);
