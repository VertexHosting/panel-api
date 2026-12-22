use super::{
    ServiceError,
    db::{MenuItem, MenuItemType as Kind},
};
use serde_json::{Map, Value};

// Keep numeric controls exact in the browser.
const MAX_INTEGER: i64 = (1_i64 << 53) - 1;

const MAX_TEXT: usize = 4096;

pub(super) fn validate_options(
    kind: Kind,
    options: &Map<String, Value>,
) -> Result<(), ServiceError> {
    match kind {
        Kind::InputInt | Kind::Slider => {
            bounds(kind, options)?;
        }
        Kind::Select => {
            choices(options)?;
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn argument(item: &MenuItem, value: &Value) -> Result<String, ServiceError> {
    let options = item
        .options
        .as_object()
        .ok_or(ServiceError::Validation("Invalid menu options"))?;
    match item.item_type {
        Kind::InputInt | Kind::Slider => {
            let (min, max, step) = bounds(item.item_type, options)?;
            let n = value.as_i64().filter(|n| (min..=max).contains(n)).ok_or(
                ServiceError::Validation("Choose a whole number within the allowed range"),
            )?;
            let base = if matches!(item.item_type, Kind::Slider) || options.contains_key("min") {
                min
            } else {
                0
            };
            if (n - base) % step != 0 {
                return Err(ServiceError::Validation(
                    "Choose a number that matches the step",
                ));
            }
            Ok(n.to_string())
        }
        Kind::Bool => value
            .as_bool()
            .map(|b| b.to_string())
            .ok_or(ServiceError::Validation("Expected true or false")),
        Kind::Select if !choices(options)?.contains(value) => {
            Err(ServiceError::Validation("Choose a listed option"))
        }
        Kind::Select | Kind::InputStr => value
            .as_str()
            .filter(|s| s.len() <= MAX_TEXT && !s.contains('\0'))
            .map(str::to_owned)
            .ok_or(ServiceError::Validation(
                "Enter text up to 4096 bytes without NUL characters",
            )),
        _ => Err(ServiceError::Validation("This item cannot be changed")),
    }
}

pub(super) fn reading(item: &MenuItem, stdout: &str) -> Result<Value, ServiceError> {
    let text = stdout
        .strip_suffix("\r\n")
        .or_else(|| stdout.strip_suffix('\n'))
        .unwrap_or(stdout);
    let invalid = ServiceError::Validation("The getter returned an invalid value");
    let value = match item.item_type {
        Kind::Bool => match text.trim() {
            "true" | "1" => Value::Bool(true),
            "false" | "0" => Value::Bool(false),
            _ => return Err(invalid),
        },
        Kind::InputInt | Kind::Slider => {
            Value::from(text.trim().parse::<i64>().map_err(|_| invalid)?)
        }
        Kind::Progress => {
            let percent = text
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|n| (0.0..=100.0).contains(n))
                .ok_or(invalid)?;
            return Ok(Value::from(percent));
        }
        Kind::ReadOnly | Kind::Badge => return Ok(Value::from(text)),
        Kind::InputStr | Kind::Select => Value::from(text),
        _ => return Err(invalid),
    };
    argument(item, &value)?;
    Ok(value)
}

fn number(options: &Map<String, Value>, key: &str, default: i64) -> Result<i64, ServiceError> {
    match options.get(key) {
        None => Ok(default),
        Some(value) => value
            .as_i64()
            .filter(|n| (-MAX_INTEGER..=MAX_INTEGER).contains(n))
            .ok_or(ServiceError::Validation(
                "Use whole numbers for min, max and step",
            )),
    }
}

fn bounds(kind: Kind, options: &Map<String, Value>) -> Result<(i64, i64, i64), ServiceError> {
    let slider = matches!(kind, Kind::Slider);
    let min = number(options, "min", if slider { 0 } else { -MAX_INTEGER })?;
    let max = number(options, "max", if slider { 100 } else { MAX_INTEGER })?;
    let step = number(options, "step", 1)?;
    if step <= 0 || min > max || (slider && min == max) {
        return Err(ServiceError::Validation(
            "Check the range and use a positive step",
        ));
    }
    Ok((min, max, step))
}

fn choices(options: &Map<String, Value>) -> Result<&[Value], ServiceError> {
    let choices =
        options
            .get("choices")
            .and_then(Value::as_array)
            .ok_or(ServiceError::Validation(
                "Provide a list of choices for this select",
            ))?;
    if choices.is_empty()
        || choices.iter().any(|v| {
            !v.as_str().is_some_and(|s| {
                !s.trim().is_empty() && s.len() <= MAX_TEXT && !s.contains(['\r', '\n', '\0'])
            })
        })
    {
        return Err(ServiceError::Validation(
            "Provide nonempty, single-line text choices",
        ));
    }
    Ok(choices)
}
