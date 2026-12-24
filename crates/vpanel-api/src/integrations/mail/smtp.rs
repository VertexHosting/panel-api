use super::{
    Email,
    template::{EmailBody, LOGO_ID},
};
use crate::config::mail::{Security, SmtpConfig};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Attachment, Mailbox, MultiPart, SinglePart, header::ContentType},
    transport::smtp::{Error as SmtpError, authentication::Credentials},
};
use std::time::Duration;
use tokio::time::{sleep, timeout};

const TIMEOUT: Duration = Duration::from_secs(12);

type Client = AsyncSmtpTransport<Tokio1Executor>;

pub(crate) async fn check(config: &SmtpConfig, password: Option<&str>) -> Result<(), &'static str> {
    let client = client(config, password)?;
    match timeout(TIMEOUT, client.test_connection()).await {
        Ok(Ok(true)) => Ok(()),
        Ok(Ok(false)) => Err("The SMTP server did not accept the connection check"),
        Ok(Err(error)) => Err(reason(&error)),
        Err(_) => Err("SMTP connection timed out"),
    }
}

pub(super) async fn send(
    config: &SmtpConfig,
    password: Option<&str>,
    email: &Email,
    name: String,
    address: &str,
    body: EmailBody,
) -> Result<(), &'static str> {
    let mailer = client(config, password)?;
    let message = message(email, name, address, body)?;

    // Retry only explicit temporary rejections. An ambiguous timeout might mean delivery succeeded.
    let mut attempts = 1;
    loop {
        match timeout(TIMEOUT, mailer.send(message.clone())).await {
            Ok(Ok(_)) => return Ok(()),
            Ok(Err(error)) if error.is_transient() && attempts < super::transport::MAX_ATTEMPTS => {
                sleep(Duration::from_secs(u64::from(attempts))).await;
                attempts += 1;
            }
            Ok(Err(error)) => return Err(reason(&error)),
            Err(_) => return Err("SMTP delivery timed out"),
        }
    }
}

fn client(config: &SmtpConfig, password: Option<&str>) -> Result<Client, &'static str> {
    let mut builder = match config.security {
        Security::StartTls => Client::starttls_relay(&config.host),
        Security::Tls => Client::relay(&config.host),
    }
    .map_err(|_| "Could not initialize SMTP encryption")?
    .port(config.port)
    .timeout(Some(TIMEOUT));

    if let Some(password) = password {
        builder = builder.credentials(Credentials::new(
            config.username.clone(),
            password.to_owned(),
        ));
    }
    Ok(builder.build())
}

// SMTP replies may quote credentials or message contents. Never forward them to the UI or logs.
fn reason(error: &SmtpError) -> &'static str {
    if error.is_tls() {
        "SMTP TLS negotiation failed. Check the hostname, certificate and security mode."
    } else if error.is_timeout() {
        "SMTP connection timed out"
    } else if error
        .status()
        .is_some_and(|code| matches!(u16::from(code), 534 | 535 | 530))
    {
        "SMTP authentication failed. Check the login and password."
    } else if error.is_transient() {
        "The SMTP server is temporarily unavailable"
    } else if error.is_permanent() {
        "The SMTP server rejected the request"
    } else {
        "Could not connect to SMTP. Check the host, port, security mode and TLS certificate."
    }
}

fn message(
    email: &Email,
    name: String,
    address: &str,
    body: EmailBody,
) -> Result<Message, &'static str> {
    let sender = address.parse().map_err(|_| "Invalid SMTP sender address")?;
    let recipient = email
        .recipient
        .parse()
        .map_err(|_| "Invalid SMTP recipient address")?;

    let parts = if let Some(logo) = body.logo {
        let png = ContentType::parse("image/png").map_err(|_| "Invalid logo content type")?;
        let image = Attachment::new_inline(LOGO_ID.to_owned()).body(logo.to_vec(), png);
        let html = MultiPart::related()
            .singlepart(SinglePart::html(body.html))
            .singlepart(image);
        MultiPart::alternative()
            .singlepart(SinglePart::plain(body.text))
            .multipart(html)
    } else {
        MultiPart::alternative_plain_html(body.text, body.html)
    };

    Message::builder()
        .from(Mailbox::new((!name.is_empty()).then_some(name), sender))
        .to(Mailbox::new(None, recipient))
        .subject(&email.action.subject)
        .multipart(parts)
        .map_err(|_| "Could not compose the SMTP message")
}
