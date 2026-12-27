//! Email over SMTP with TLS from the start (port 465). Nothing is kept between two emails.

use lettre::message::{Mailbox, MultiPart};
use lettre::transport::smtp::authentication::Credentials;
use lettre::{Message, SmtpTransport, Transport};

use crate::config::Smtp;

#[derive(Debug, Clone, PartialEq)]
pub struct Email {
    pub subject: String,
    pub text: String,
    pub html: String,
}

pub enum Mailer {
    Off,
    Smtp(Smtp),
    /// Collects the emails, for tests. `fail` makes every send fail.
    Fake {
        sent: std::sync::Mutex<Vec<Email>>,
        fail: std::sync::atomic::AtomicBool,
        /// What happens while an email is on its way.
        during: std::sync::Mutex<Option<Box<dyn FnMut() + Send>>>,
    },
}

impl Mailer {
    pub fn fake() -> Mailer {
        Mailer::Fake { sent: Default::default(), fail: Default::default(), during: Default::default() }
    }

    pub fn is_on(&self) -> bool {
        !matches!(self, Mailer::Off)
    }

    /// Whether the mail server took the email. A failure is logged here.
    pub async fn send(&self, email: Email) -> bool {
        match self {
            Mailer::Off => false,
            Mailer::Fake { sent, fail, during } => {
                if let Some(during) = during.lock().unwrap().as_mut() {
                    during();
                }

                if fail.load(std::sync::atomic::Ordering::SeqCst) {
                    return false;
                }

                sent.lock().unwrap().push(email);

                true
            }
            Mailer::Smtp(smtp) => {
                let smtp = smtp.clone();
                let result = tokio::task::spawn_blocking(move || deliver(&smtp, email)).await;

                match result {
                    Ok(Ok(())) => true,
                    Ok(Err(error)) => {
                        eprintln!("email not sent: {error}");

                        false
                    }
                    Err(_) => false,
                }
            }
        }
    }
}

fn message(smtp: &Smtp, email: Email) -> Result<Message, String> {
    let address = |name: &str, text: &str| {
        text.parse::<Mailbox>().map_err(|_| format!("PAGEPATROL_{name} is not an email address"))
    };
    let from = address("MAIL_FROM", &smtp.from)?;
    let name = from.name.unwrap_or_else(|| "PagePatrol".to_string());

    Message::builder()
        .from(Mailbox::new(Some(name), from.email))
        .to(address("MAIL_TO", &smtp.to)?)
        .subject(email.subject)
        .multipart(MultiPart::alternative_plain_html(email.text, email.html))
        .map_err(|_| "could not build the message".to_string())
}

/// The errors name only the step or the code: the text of a mail server can hold an address.
fn deliver(smtp: &Smtp, email: Email) -> Result<(), String> {
    let message = message(smtp, email)?;
    let transport = SmtpTransport::relay(&smtp.host)
        .map_err(|_| "could not set up TLS".to_string())?
        .port(smtp.port)
        .credentials(Credentials::new(smtp.user.clone(), smtp.password.clone()))
        .timeout(Some(std::time::Duration::from_secs(20)))
        .build();

    match transport.send(&message) {
        Ok(_) => Ok(()),
        Err(error) => Err(match error.status() {
            Some(code) => format!("the mail server answered {code}"),
            None if error.is_timeout() => "the mail server did not answer in time".to_string(),
            None => "could not reach the mail server".to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subject_from_outside_cannot_add_headers() {
        let smtp = Smtp {
            host: String::new(),
            port: 465,
            user: String::new(),
            password: String::new(),
            from: "stats@example.com".to_string(),
            to: "owner@example.com".to_string(),
        };
        let email = Email {
            subject: "New error\r\nBcc: thief@example.com".to_string(),
            text: "text".to_string(),
            html: "<p>html</p>".to_string(),
        };
        let sent = message(&smtp, email).unwrap();
        let text = String::from_utf8(sent.formatted()).unwrap();

        assert_eq!(sent.envelope().to().len(), 1);
        assert!(!text.lines().any(|line| line.starts_with("Bcc:")), "{text}");
        assert!(text.contains("From: PagePatrol <stats@example.com>"), "{text}");
    }
}
