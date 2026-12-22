-- Deploy separately from recognized_ips, which may already be installed.
ALTER TABLE verification_tokens ADD COLUMN IF NOT EXISTS login_ip INET;
ALTER TABLE verification_tokens DROP CONSTRAINT IF EXISTS verification_tokens_purpose_check;
ALTER TABLE verification_tokens ADD CONSTRAINT verification_tokens_purpose_check
    CHECK (purpose IN ('verify_email', 'reset_password', 'change_email', 'verify_ip'));
ALTER TABLE verification_tokens DROP CONSTRAINT IF EXISTS verification_tokens_login_ip_check;
ALTER TABLE verification_tokens ADD CONSTRAINT verification_tokens_login_ip_check
    CHECK ((purpose = 'verify_ip') = (login_ip IS NOT NULL));
