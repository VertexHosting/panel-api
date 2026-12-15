use email_address::{EmailAddress, Options};

pub fn normalize(value: &str) -> Option<String> {
    let value = value.trim().to_ascii_lowercase();

    if !(5..=254).contains(&value.len()) || value.chars().any(char::is_control) {
        return None;
    }

    // Account identities are bare addresses, never display-name variants of a mailbox.
    let options = Options::default()
        .without_display_text()
        .without_domain_literal()
        .with_required_tld();

    EmailAddress::parse_with_options(&value, options).ok()?;

    Some(value)
}
