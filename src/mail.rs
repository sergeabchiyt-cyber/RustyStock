//! Outgoing email over SMTP. Without SMTP settings nothing is sent and the app says so.

use crate::config::{Smtp, SmtpTls};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{
        Mailbox, MultiPart,
        header::{HeaderName, HeaderValue},
    },
    transport::smtp::authentication::Credentials,
};

pub struct Mailer {
    transport: AsyncSmtpTransport<Tokio1Executor>,
    from: Mailbox,
}

pub struct Email {
    pub to: String,
    pub subject: String,
    pub text: String,
    pub html: String,
    /// One-click unsubscribe address, for the digest.
    pub unsubscribe: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum MailError {
    #[error("MAIL_FROM isn't a valid address: {0}")]
    From(lettre::address::AddressError),
    #[error("address: {0}")]
    Address(#[from] lettre::address::AddressError),
    #[error("message: {0}")]
    Message(#[from] lettre::error::Error),
    #[error("SMTP: {0}")]
    Smtp(#[from] lettre::transport::smtp::Error),
}

impl Mailer {
    pub fn new(smtp: &Smtp) -> Result<Self, MailError> {
        type Transport = AsyncSmtpTransport<Tokio1Executor>;
        let mut builder = match smtp.tls {
            SmtpTls::Implicit => Transport::relay(&smtp.host)?,
            SmtpTls::StartTls => Transport::starttls_relay(&smtp.host)?,
            SmtpTls::None => Transport::builder_dangerous(&smtp.host),
        }
        .port(smtp.port);
        if let (Some(user), Some(password)) = (&smtp.user, &smtp.password) {
            builder = builder.credentials(Credentials::new(user.clone(), password.clone()));
        }
        let from: Mailbox = smtp.from.parse().map_err(MailError::From)?;
        Ok(Self {
            transport: builder.build(),
            from: match from.name {
                Some(_) => from,
                None => Mailbox::new(Some("RustyStock".into()), from.email),
            },
        })
    }

    pub async fn test(&self) -> Result<bool, MailError> {
        Ok(self.transport.test_connection().await?)
    }

    pub async fn send(&self, email: Email) -> Result<(), MailError> {
        let mut message = Message::builder()
            .from(self.from.clone())
            .to(Mailbox::new(None, email.to.parse()?))
            .subject(email.subject)
            .multipart(MultiPart::alternative_plain_html(email.text, email.html))?;
        if let Some(url) = email.unsubscribe {
            let mut raw = |name: &'static str, value: String| {
                message
                    .headers_mut()
                    .insert_raw(HeaderValue::new(HeaderName::new_from_ascii_str(name), value));
            };
            raw("List-Unsubscribe", format!("<{url}>"));
            raw("List-Unsubscribe-Post", "List-Unsubscribe=One-Click".to_owned());
        }
        self.transport.send(message).await?;
        Ok(())
    }
}
