-- One installation-wide record, independent of the active appearance preset.
CREATE TABLE IF NOT EXISTS panel_settings (
    id BIGINT PRIMARY KEY,
    frontend_url TEXT NOT NULL CHECK (length(frontend_url) BETWEEN 1 AND 2048),
    email_from_address TEXT NOT NULL CHECK (length(email_from_address) BETWEEN 5 AND 254),
    email_from_name TEXT NOT NULL CHECK (length(email_from_name) <= 100),
    resend_api_key_encrypted BYTEA NOT NULL CHECK (octet_length(resend_api_key_encrypted) > 0),
    revision BIGINT NOT NULL DEFAULT 1 CHECK (revision > 0),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE UNIQUE INDEX IF NOT EXISTS panel_settings_singleton ON panel_settings ((true));
