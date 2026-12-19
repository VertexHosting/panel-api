use super::ProfileService;
use crate::{
    db::auth::{self, sessions, users, verification},
    services::{
        auth::{Error, ensure_available, validation},
        sessions::Principal,
    },
};

impl ProfileService {
    pub async fn change_password(
        &self,
        principal: &Principal,
        current_password: String,
        new_password: String,
    ) -> Result<(), Error> {
        validation::existing_password(&current_password)?;
        validation::new_password(&new_password)?;

        let verified_hash = self.verify_password(principal, current_password).await?;
        let new_hash = self.passwords.hash(new_password).await?;

        let mut transaction = auth::begin(&self.pool).await?;
        let current = users::lock(&mut transaction, principal.session()?.user_id)
            .await?
            .ok_or(Error::Unauthorized)?;
        ensure_available(&current)?;

        if current.password_hash != verified_hash {
            return Err(Error::InvalidCredentials);
        }

        users::set_password(&mut transaction, current.id, &new_hash).await?;
        sessions::delete_all(&mut transaction, current.id).await?;
        verification::delete_for_user(&mut transaction, current.id).await?;

        transaction.commit().await?;

        Ok(())
    }

    pub async fn delete(&self, principal: &Principal, password: String) -> Result<(), Error> {
        validation::existing_password(&password)?;
        let verified_hash = self.verify_password(principal, password).await?;

        let mut transaction = auth::begin(&self.pool).await?;
        crate::db::roles::access::lock(&mut transaction).await?;
        let current = users::lock(&mut transaction, principal.session()?.user_id)
            .await?
            .ok_or(Error::Unauthorized)?;
        ensure_available(&current)?;

        if current.password_hash != verified_hash {
            return Err(Error::InvalidCredentials);
        }

        if crate::db::roles::access::is_owner(&mut transaction, current.id).await? {
            return Err(Error::Forbidden(
                "Transfer ownership with the local CLI before deleting an Owner account",
            ));
        }

        if crate::db::workspaces::owns(&mut transaction, current.id).await? {
            return Err(Error::Forbidden(
                "Remove your owned workspaces before deleting your account",
            ));
        }
        crate::db::workspaces::clear_user(&mut transaction, current.id).await?;
        users::soft_delete(&mut transaction, current.id).await?;
        sessions::delete_all(&mut transaction, current.id).await?;
        verification::delete_for_user(&mut transaction, current.id).await?;

        transaction.commit().await?;

        Ok(())
    }

    pub(crate) async fn verify_password(
        &self,
        principal: &Principal,
        password: String,
    ) -> Result<Option<String>, Error> {
        self.limits
            .check(
                "sensitive-operation",
                &principal.session()?.user_id.to_string(),
                10,
                900,
            )
            .await?;

        let user = self.get(principal).await?;
        let stored_hash = user.password_hash;
        let valid = self.passwords.verify(password, stored_hash.clone()).await?;

        if !valid {
            return Err(Error::InvalidCredentials);
        }

        Ok(stored_hash)
    }
}
