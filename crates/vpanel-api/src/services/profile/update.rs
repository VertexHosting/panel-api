use super::{ProfileService, User};
use crate::{
    db::auth::{self, users},
    services::{
        auth::{Error, ensure_available, validation},
        sessions::Principal,
    },
};

pub struct Input {
    pub username: Option<String>,
    pub name: Option<String>,
}

impl ProfileService {
    pub async fn update(&self, principal: &Principal, input: Input) -> Result<User, Error> {
        let username = input
            .username
            .as_deref()
            .map(validation::username)
            .transpose()?;
        let name = input.name.as_deref().map(validation::name).transpose()?;

        if username.is_none() && name.is_none() {
            return Err(Error::Validation("Provide a username or name to update"));
        }

        let mut transaction = auth::begin(&self.pool).await?;
        let current = users::lock(&mut transaction, principal.session()?.user_id)
            .await?
            .ok_or(Error::Unauthorized)?;
        ensure_available(&current)?;

        let user = users::update_profile(
            &mut transaction,
            current.id,
            username.as_deref().unwrap_or(&current.username),
            name.as_deref().unwrap_or(&current.name),
        )
        .await?;

        transaction.commit().await?;

        Ok(user)
    }
}
