-- A key uses the same account, expiry and revocation checks as a login.
-- Both masks are explicit, even when one of them grants nothing.
ALTER TABLE session_tokens
    ADD COLUMN IF NOT EXISTS api_key_name TEXT,
    ADD COLUMN IF NOT EXISTS api_key_prefix TEXT,
    ADD COLUMN IF NOT EXISTS key_permissions TEXT,
    ADD COLUMN IF NOT EXISTS key_instance_permissions TEXT;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT 1 FROM pg_constraint
        WHERE conrelid = 'session_tokens'::regclass AND conname = 'session_token_kind'
    ) THEN
        ALTER TABLE session_tokens ADD CONSTRAINT session_token_kind CHECK (
            num_nonnulls(api_key_name, api_key_prefix, key_permissions, key_instance_permissions) = 0
            OR (
                num_nonnulls(api_key_name, api_key_prefix, key_permissions, key_instance_permissions) = 4
                AND char_length(api_key_name) BETWEEN 1 AND 64
                AND api_key_prefix ~ '^vpk_[0-9a-f]{8}$'
                AND key_permissions ~ '^(0|[1-9][0-9]*)$'
                AND key_instance_permissions ~ '^(0|[1-9][0-9]*)$'
            )
        );
    END IF;
END $$;
