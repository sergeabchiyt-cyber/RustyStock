//! Outgoing email over SMTP. Without SMTP settings nothing is sent and the app says so.

use crate::{
    config::{Smtp, SmtpTls},
    i18n::{Lang, m},
};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{
        Mailbox, MultiPart,
        header::{HeaderName, HeaderValue},
    },
    transport::smtp::authentication::Credentials,
};
use maud::{DOCTYPE, Markup, html};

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

/// The frame around every email. Mail clients ignore stylesheets, so styles are inline.
pub fn frame(lang: Lang, heading: &str, body: Markup, footer: Markup) -> String {
    html! {
        (DOCTYPE)
        html lang=(lang.code()) dir=(lang.dir()) {
            head { meta charset="utf-8"; title { (heading) } }
            body style="margin:0;background:#e9ecec;color:#15191a;font:16px/1.55 Arial,sans-serif" {
                div style="max-width:560px;margin:0 auto;padding:32px 24px" {
                    p style="margin:0 0 24px;font-weight:bold" { "RustyStock" }
                    h1 style="margin:0 0 16px;font-size:24px;line-height:1.25" { (heading) }
                    (body)
                    div style="margin-top:32px;padding-top:16px;border-top:1px solid #c3cac9;font-size:13px;color:#4e5859" {
                        (footer)
                        p style="margin:8px 0 0" { (lang.t(m::DISCLAIMER)) }
                    }
                }
            }
        }
    }
    .into_string()
}

pub fn button(label: &str, url: &str) -> Markup {
    html! {
        p style="margin:24px 0" {
            a href=(url) style="display:inline-block;background:#15191a;color:#ffffff;padding:12px 20px;text-decoration:none;font-weight:bold" { (label) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_escapes_and_sets_direction() {
        let html = frame(Lang::Ar, "<b>", html! { p { "x" } }, html! {});
        assert!(html.contains("dir=\"rtl\"") && html.contains("&lt;b&gt;"));
    }
}
