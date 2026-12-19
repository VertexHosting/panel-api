pub mod create;
pub mod update;

use crate::{
    db::vnode_locations,
    services::context::{Error, ServiceContext},
};

pub use vnode_locations::{Location, PublicLocation};

#[derive(Clone)]
pub struct LocationService {
    context: ServiceContext,
}

impl LocationService {
    pub fn new(context: ServiceContext) -> Self {
        Self { context }
    }

    pub async fn list(&self, before: Option<i64>, limit: i64) -> Result<Vec<Location>, Error> {
        Ok(vnode_locations::list(self.context.pool(), before, limit).await?)
    }

    pub async fn get(&self, id: i64) -> Result<Location, Error> {
        vnode_locations::get(self.context.pool(), id)
            .await?
            .ok_or(Error::NotFound("vNode location not found"))
    }

    async fn validate_timezone(&self, name: Option<&str>) -> Result<(), Error> {
        if let Some(name) = name
            && (name.len() > 100
                || !vnode_locations::timezone_exists(self.context.pool(), name).await?)
        {
            return Err(Error::Validation(
                "Use a time zone such as Europe/Berlin or UTC",
            ));
        }
        Ok(())
    }

    pub async fn public_list(
        &self,
        before: Option<i64>,
        limit: i64,
        country: Option<String>,
        city: Option<String>,
    ) -> Result<Vec<PublicLocation>, Error> {
        let country = country_code(country)?;
        let city = short_text(city)?;
        Ok(vnode_locations::public_list(
            self.context.pool(),
            before,
            limit,
            country.as_deref(),
            city.as_deref(),
        )
        .await?)
    }
}

fn short_text(value: Option<String>) -> Result<Option<String>, Error> {
    let Some(value) = value else { return Ok(None) };
    let value = value.trim();
    if !(1..=100).contains(&value.chars().count()) || value.chars().any(char::is_control) {
        return Err(Error::Validation(
            "Use 1–100 characters for location details, or clear the field",
        ));
    }
    Ok(Some(value.to_owned()))
}

fn country_code(value: Option<String>) -> Result<Option<String>, Error> {
    let Some(code) = value else { return Ok(None) };
    let code = code.trim();
    if code.len() != 2 || !code.bytes().all(|c| c.is_ascii_alphabetic()) {
        return Err(Error::Validation(
            "Use a two-letter country code such as DE",
        ));
    }
    Ok(Some(code.to_ascii_uppercase()))
}
