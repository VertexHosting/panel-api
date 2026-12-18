use crate::response::ApiError;
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Cursor};
use vertex_blueprint::{Error, Limits, MAX_INSTRUCTIONS_BODY, Package, Value as Input};

pub(super) fn invalid(error: Error) -> ApiError {
    let message = match error {
        Error::Toml(error) => format!("Invalid Blueprint.toml: {}", error.message()),
        other => other.to_string(),
    };
    ApiError::Blueprint(message.chars().take(300).collect())
}

pub(crate) fn package(bytes: &[u8]) -> Result<Package, ApiError> {
    let package = Package::read(Cursor::new(bytes), Limits::default()).map_err(invalid)?;
    super::menus::DefaultMenus::validate_options(&package)?;
    let manifest = package.manifest();
    if manifest.installation.is_none() && manifest.application.is_none() {
        return Err(ApiError::BadRequest(
            "This blueprint has no installer or application",
        ));
    }
    Ok(package)
}

pub fn metadata(bytes: &[u8]) -> Result<vertex_blueprint::Blueprint, ApiError> {
    Ok(package(bytes)?.manifest().blueprint.clone())
}

// Keep signed 64-bit values intact all the way through browser form fields.
fn display_value(input: &Input) -> String {
    match input {
        Input::String(value) => value.clone(),
        Input::Integer(value) => value.to_string(),
        Input::Boolean(value) => value.to_string(),
    }
}

pub fn inspect(bytes: &[u8]) -> Result<Value, ApiError> {
    let package = package(bytes)?;
    let manifest = package.manifest();
    let menus = manifest
        .menus
        .iter()
        .map(|menu| {
            json!({
                "name": menu.name,
                "scope": menu.scope,
                "items": menu.items.len(),
                "has_scripts": menu.items.iter().any(|item| item.script.is_some()),
            })
        })
        .collect::<Vec<_>>();
    let variables = manifest
        .variables
        .iter()
        .map(|(key, variable)| {
            (
                key,
                json!({
                    "name": variable.name,
                    "description": variable.description,
                    "type": variable.kind,
                    "editable": variable.editable,
                    "default": variable.default.as_ref().map(display_value),
                    "min": variable.min.map(|n| n.to_string()),
                    "max": variable.max.map(|n| n.to_string()),
                    "choices": variable.choices.iter().map(display_value).collect::<Vec<_>>(),
                }),
            )
        })
        .collect::<BTreeMap<_, _>>();

    Ok(json!({
        "blueprint": manifest.blueprint,
        "environment": manifest.environment,
        "requirements": manifest.requirements,
        "network": manifest.network,
        "variables": variables,
        "menus": menus,
        "application": manifest.application.as_ref().map(|app| &app.name),
        "installer": manifest.installation.as_ref().map(|install| &install.script),
    }))
}

pub fn resolve(package: &Package, variables: BTreeMap<String, String>) -> Result<Value, ApiError> {
    let mut inputs = BTreeMap::new();
    for (key, raw) in variables {
        let variable = package
            .manifest()
            .variables
            .get(&key)
            .ok_or(ApiError::BadRequest("Unknown blueprint variable"))?;
        let value = Input::from_input(variable.kind, &raw)
            .map_err(|_| ApiError::Blueprint(format!("Invalid value for {key}")))?;
        inputs.insert(key, value);
    }
    let instructions = package.resolve(&inputs).map_err(invalid)?;
    let value = serde_json::to_value(instructions).map_err(|_| ApiError::Internal)?;
    if serde_json::to_vec(&value)
        .map_err(|_| ApiError::Internal)?
        .len()
        > MAX_INSTRUCTIONS_BODY
    {
        return Err(ApiError::BadRequest(
            "Resolved blueprint exceeds the vNode limit of 12 MiB",
        ));
    }
    Ok(value)
}
