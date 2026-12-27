//! Email over SMTP with TLS from the start (port 465). Nothing is kept between two emails.

use lettre::message::MultiPart;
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
    },
}

impl Mailer {
    pub fn fake() -> Mailer {
        Mailer::Fake { sent: Default::default(), fail: Default::default() }
    }

    pub fn is_on(&self) -> bool {
        !matches!(self, Mailer::Off)
    }

    /// Whether the mail server took the email. A failure is logged here.
    pub async fn send(&self, email: Email) -> bool {
        match self {
            Mailer::Off => false,
            Mailer::Fake { sent, fail } => {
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

/// The errors name only the step or the code: the text of a mail server can hold an address.
fn deliver(smtp: &Smtp, email: Email) -> Result<(), String> {
    let address =
        |text: &str| text.parse().map_err(|_| "PAGEPULSE_MAIL_FROM or PAGEPULSE_MAIL_TO is not an address".to_string());
    let from: lettre::message::Mailbox = address(&smtp.from)?;
    let from = lettre::message::Mailbox::new(Some(from.name.unwrap_or_else(|| "Pagepulse".to_string())), from.email);
    let message = Message::builder()
        .from(from)
        .to(address(&smtp.to)?)
        .subject(email.subject)
        .multipart(MultiPart::alternative_plain_html(email.text, email.html))
        .map_err(|_| "could not build the message".to_string())?;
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
