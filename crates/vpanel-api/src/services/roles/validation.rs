use super::AccessError;

pub fn name(value: &str) -> Result<String, AccessError> {
    let value = value.trim();

    if !(1..=100).contains(&value.chars().count()) || value.chars().any(char::is_control) {
        return Err(AccessError::Validation(
            "Role name must contain 1–100 characters without control characters",
        ));
    }

    Ok(value.to_owned())
}

pub fn description(value: Option<String>) -> Result<Option<String>, AccessError> {
    match value {
        Some(value) => {
            let value = value.trim();

            if !(1..=5000).contains(&value.chars().count()) || value.contains('\0') {
                return Err(AccessError::Validation(
                    "Role description must contain 1–5000 characters",
                ));
            }

            Ok(Some(value.to_owned()))
        }
        None => Ok(None),
    }
}

pub fn color(value: Option<String>) -> Result<Option<String>, AccessError> {
    match value {
        Some(value) if value.len() == 6 && value.bytes().all(|byte| byte.is_ascii_hexdigit()) => {
            Ok(Some(value.to_ascii_uppercase()))
        }
        Some(_) => Err(AccessError::Validation(
            "Role color must be six hexadecimal characters without #",
        )),
        None => Ok(None),
    }
}
