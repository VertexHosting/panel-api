use super::error::Error;
use crate::db::auth::users::User;

pub fn ensure_available(user: &User) -> Result<(), Error> {
    if user.deleted_at.is_some() || user.acc_disabled_at.is_some() {
        return Err(Error::AccountUnavailable);
    }

    Ok(())
}
