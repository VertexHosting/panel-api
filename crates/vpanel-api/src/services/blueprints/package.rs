use super::BlueprintService;
use crate::{response::ApiError, services::instances::menus::DefaultMenus};
use serde_json::{Value, json};
use std::{collections::BTreeMap, io::Cursor};
use vertex_blueprint::{
    Error as BlueprintError, Limits, MAX_INSTRUCTIONS_BODY, Package, Value as BlueprintValue,
};

impl BlueprintService {
    pub(crate) fn invalid_blueprint(error: BlueprintError) -> ApiError {
        let message = match error {
            BlueprintError::Toml(error) => format!("Invalid Blueprint.toml: {}", error.message()),
            other => other.to_string(),
        };
        ApiError::Blueprint(message.chars().take(300).collect())
    }

    pub(crate) fn read_package(bytes: &[u8]) -> Result<Package, ApiError> {
        let package = Package::read(Cursor::new(bytes), Limits::default())
            .map_err(Self::invalid_blueprint)?;
        DefaultMenus::validate_options(&package)?;
        let manifest = package.manifest();
        if manifest.installation.is_none() && manifest.managed_applications().next().is_none() {
            return Err(ApiError::BadRequest(
                "This blueprint has no installer or application",
            ));
        }
        Ok(package)
    }

    pub fn package_metadata(bytes: &[u8]) -> Result<vertex_blueprint::Blueprint, ApiError> {
        Ok(Self::read_package(bytes)?.manifest().blueprint.clone())
    }

    pub fn inspect_package(bytes: &[u8]) -> Result<Value, ApiError> {
        let package = Self::read_package(bytes)?;
        let manifest = package.manifest();
        let mut menus = Vec::new();
        for menu in &manifest.menus {
            let has_scripts = menu.items.iter().any(|item| item.script.is_some());
            menus.push(json!({
                "name": menu.name,
                "scope": menu.scope,
                "application": menu.application,
                "items": menu.items.len(),
                "has_scripts": has_scripts,
            }));
        }

        let mut applications = Vec::new();
        for app in manifest.managed_applications() {
            applications.push(json!({
                "key": app.key.as_deref().unwrap_or(vertex_blueprint::MAIN_APPLICATION),
                "name": app.name,
                "start_automatically": app.start_automatically,
                "depends_on": app.depends_on,
            }));
        }

        let mut variables = BTreeMap::new();
        for (key, variable) in &manifest.variables {
            let choices: Vec<_> = variable.choices.iter().map(Self::display_value).collect();
            variables.insert(
                key,
                json!({
                    "name": variable.name,
                    "description": variable.description,
                    "type": variable.kind,
                    "editable": variable.editable,
                    "default": variable.default.as_ref().map(Self::display_value),
                    "min": variable.min.map(|n| n.to_string()),
                    "max": variable.max.map(|n| n.to_string()),
                    "choices": choices,
                }),
            );
        }

        Ok(json!({
            "blueprint": manifest.blueprint,
            "environment": manifest.environment,
            "requirements": manifest.requirements,
            "network": manifest.network,
            "variables": variables,
            "menus": menus,
            "applications": applications,
            "application": manifest.application.as_ref().map(|app| &app.name),
            "installer": manifest.installation.as_ref().map(|install| &install.script),
        }))
    }

    pub fn resolve_package(
        package: &Package,
        variables: BTreeMap<String, String>,
    ) -> Result<Value, ApiError> {
        let mut inputs = BTreeMap::new();
        for (key, raw) in variables {
            let variable = package
                .manifest()
                .variables
                .get(&key)
                .ok_or(ApiError::BadRequest("Unknown blueprint variable"))?;
            let value = BlueprintValue::from_input(variable.kind, &raw)
                .map_err(|_| ApiError::Blueprint(format!("Invalid value for {key}")))?;
            inputs.insert(key, value);
        }
        let instructions = package.resolve(&inputs).map_err(Self::invalid_blueprint)?;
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

    // Keep signed 64-bit values intact all the way through browser form fields.
    fn display_value(input: &BlueprintValue) -> String {
        match input {
            BlueprintValue::String(value) => value.clone(),
            BlueprintValue::Integer(value) => value.to_string(),
            BlueprintValue::Boolean(value) => value.to_string(),
        }
    }
}
