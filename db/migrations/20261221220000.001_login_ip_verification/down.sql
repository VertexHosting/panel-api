DELETE FROM verification_tokens WHERE purpose = 'verify_ip';
ALTER TABLE verification_tokens DROP CONSTRAINT IF EXISTS verification_tokens_login_ip_check;
ALTER TABLE verification_tokens DROP COLUMN IF EXISTS login_ip;
ALTER TABLE verification_tokens DROP CONSTRAINT IF EXISTS verification_tokens_purpose_check;
ALTER TABLE verification_tokens ADD CONSTRAINT verification_tokens_purpose_check
    CHECK (purpose IN ('verify_email', 'reset_password', 'change_email'));
