#[derive(Clone, Copy)]
pub enum Purpose {
    VerifyEmail,
    Setup,
    ResetPassword,
    ChangeEmail,
}

impl Purpose {
    pub fn as_str(self) -> &'static str {
        match self {
            // Setup verifies the email of an account with no password. A resend
            // replaces the same verification slot, never a password reset.
            Self::VerifyEmail | Self::Setup => "verify_email",
            Self::ResetPassword => "reset_password",
            Self::ChangeEmail => "change_email",
        }
    }

    pub(super) fn lifetime_seconds(self) -> i32 {
        match self {
            Self::VerifyEmail | Self::Setup => 24 * 60 * 60,
            Self::ResetPassword => 30 * 60,
            Self::ChangeEmail => 60 * 60,
        }
    }

    pub(super) fn path(self) -> &'static str {
        match self {
            Self::VerifyEmail => "auth/verify-email",
            Self::Setup => "auth/setup",
            Self::ResetPassword => "auth/reset-password",
            Self::ChangeEmail => "auth/verify-email-change",
        }
    }

    pub(super) fn subject(self, panel: &str) -> String {
        match self {
            Self::VerifyEmail => format!("Verify your email for {panel}"),
            Self::Setup => format!("Set up your {panel} account"),
            Self::ResetPassword => format!("Reset your {panel} password"),
            Self::ChangeEmail => format!("Confirm your new email for {panel}"),
        }
    }

    pub(super) fn description(self) -> &'static str {
        match self {
            Self::VerifyEmail => {
                "Verify your email address to finish creating your account. This link expires in 24 hours."
            }
            Self::Setup => {
                "An administrator created an account for you. Verify your email and set your password using this link within 24 hours."
            }
            Self::ResetPassword => {
                "Use the link below to reset your password. This link expires in 30 minutes."
            }
            Self::ChangeEmail => "Confirm your new email address using this link within one hour.",
        }
    }
}
