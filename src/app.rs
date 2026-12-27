//! What every request handler and scheduled job shares.

use std::sync::Arc;

use crate::auth::Auth;
use crate::config::Config;
use crate::db::Db;
use crate::errors::Memory;
use crate::limits::Limits;
use crate::mail::Mailer;

/// Milliseconds since 1970, replaceable in tests.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| jiff::Timestamp::now().as_millisecond())
}

pub struct App {
    pub config: Config,
    pub db: Db,
    pub auth: Auth,
    pub limits: Limits,
    pub mailer: Mailer,
    pub clock: Clock,
    pub errors: Memory,
}

pub type Shared = Arc<App>;

impl App {
    pub fn now(&self) -> i64 {
        (self.clock)()
    }
}
