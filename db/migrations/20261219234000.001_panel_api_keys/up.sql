-- The creator is provenance only. No account owns or authorizes this credential.
CREATE TABLE IF NOT EXISTS panel_api_keys (
    id BIGINT PRIMARY KEY,
    name TEXT NOT NULL CHECK (char_length(name) BETWEEN 1 AND 64),
    prefix TEXT NOT NULL CHECK (prefix ~ '^vpa_[0-9a-f]{8}$'),
    token_hash BYTEA NOT NULL UNIQUE CHECK (octet_length(token_hash) = 32),
    permissions TEXT NOT NULL CHECK (char_length(permissions) <= 1234 AND permissions ~ '^[1-9][0-9]*$'),
    created_by BIGINT REFERENCES users(id) ON DELETE SET NULL,
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_used_at TIMESTAMPTZ,
    expires_at TIMESTAMPTZ NOT NULL CHECK (expires_at > created_at)
);

-- A queued import rechecks the credential that initiated the reinstall.
ALTER TABLE instance_menu_imports
    ALTER COLUMN actor_id DROP NOT NULL,
    ALTER COLUMN session_id DROP NOT NULL,
    ADD COLUMN IF NOT EXISTS panel_api_key_id BIGINT REFERENCES panel_api_keys(id) ON DELETE CASCADE;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint WHERE conrelid = 'instance_menu_imports'::regclass
            AND conname = 'menu_import_identity'
    ) THEN
        ALTER TABLE instance_menu_imports ADD CONSTRAINT menu_import_identity CHECK (
            (actor_id IS NOT NULL AND session_id IS NOT NULL AND panel_api_key_id IS NULL)
            OR (actor_id IS NULL AND session_id IS NULL AND panel_api_key_id IS NOT NULL AND admin)
        );
    END IF;
END $$;
