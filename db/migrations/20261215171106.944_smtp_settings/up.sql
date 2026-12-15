-- Existing installations keep using their encrypted Resend key.
ALTER TABLE panel_settings
    ADD COLUMN IF NOT EXISTS mail_provider TEXT NOT NULL DEFAULT 'resend'
        CHECK (mail_provider IN ('resend', 'smtp', 'disabled')),
    ADD COLUMN IF NOT EXISTS smtp_config JSONB,
    ADD COLUMN IF NOT EXISTS smtp_password_encrypted BYTEA
        CHECK (octet_length(smtp_password_encrypted) > 0),
    ALTER COLUMN resend_api_key_encrypted DROP NOT NULL;

DO $$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_constraint
        WHERE conrelid = 'panel_settings'::regclass AND conname = 'panel_mail_delivery'
    ) THEN
        ALTER TABLE panel_settings ADD CONSTRAINT panel_mail_delivery CHECK (
            (mail_provider <> 'resend' OR resend_api_key_encrypted IS NOT NULL)
            AND (mail_provider <> 'smtp' OR smtp_config IS NOT NULL)
            AND (smtp_password_encrypted IS NOT NULL) = (COALESCE(smtp_config->>'username', '') <> '')
        );
    END IF;
END $$;
