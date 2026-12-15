-- A rollback requires a Resend key on SMTP-only installations.
ALTER TABLE IF EXISTS panel_settings
    ALTER COLUMN resend_api_key_encrypted SET NOT NULL,
    DROP CONSTRAINT IF EXISTS panel_mail_delivery,
    DROP COLUMN IF EXISTS smtp_password_encrypted,
    DROP COLUMN IF EXISTS smtp_config,
    DROP COLUMN IF EXISTS mail_provider;
