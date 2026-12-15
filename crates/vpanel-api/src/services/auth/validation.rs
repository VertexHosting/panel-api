use super::Error;

pub fn email(value: &str) -> Result<String, Error> {
    crate::security::email::normalize(value).ok_or(Error::Validation(
        "Email must be a bare email address of at most 254 bytes",
    ))
}

pub fn username(value: &str) -> Result<String, Error> {
    let value = value.trim();

    if !(2..=100).contains(&value.len())
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.'))
    {
        return Err(Error::Validation(
            "Username must be 2–100 characters using letters, numbers, dots, underscores or hyphens",
        ));
    }

    Ok(value.to_owned())
}

pub fn name(value: &str) -> Result<String, Error> {
    let value = value.trim();

    if !(3..=200).contains(&value.chars().count()) || value.chars().any(char::is_control) {
        return Err(Error::Validation(
            "Name must be 3–200 characters without control characters",
        ));
    }

    Ok(value.to_owned())
}

pub fn new_password(value: &str) -> Result<(), Error> {
    if value.chars().count() < 15 || value.len() > 1024 {
        return Err(Error::Validation(
            "Password must be at least 15 characters and at most 1024 bytes",
        ));
    }

    Ok(())
}

pub fn existing_password(value: &str) -> Result<(), Error> {
    if value.is_empty() || value.len() > 1024 {
        return Err(Error::InvalidCredentials);
    }

    Ok(())
}

pub fn tos_version(value: Option<String>) -> Result<Option<String>, Error> {
    match value {
        Some(value) if value.trim().is_empty() || value.len() > 100 => {
            Err(Error::Validation("Terms version must be 1–100 bytes"))
        }
        value => Ok(value),
    }
}
