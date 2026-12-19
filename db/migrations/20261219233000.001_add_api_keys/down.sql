DO $$
BEGIN
    IF EXISTS (
        SELECT 1 FROM pg_attribute WHERE attrelid = 'session_tokens'::regclass
            AND attname = 'api_key_name' AND NOT attisdropped
    ) THEN
        DELETE FROM session_tokens WHERE api_key_name IS NOT NULL;
    END IF;
END $$;
ALTER TABLE session_tokens
    DROP CONSTRAINT IF EXISTS session_token_kind,
    DROP COLUMN IF EXISTS api_key_name,
    DROP COLUMN IF EXISTS api_key_prefix,
    DROP COLUMN IF EXISTS key_permissions,
    DROP COLUMN IF EXISTS key_instance_permissions;
