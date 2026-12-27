//! The commands: `serve`, `set-password`, `status`, `revoke-tokens`, `import`, `backup`.

use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use mcp_starter::cli::{Getenv, Io, Outcome, oauth_status, revoke_tokens, set_password, shutdown_on_signals};
use mcp_starter::server::{ServerOptions, serve};
use mcp_starter::store::Lease;
use mcp_starter::work::Work;
use tokio::net::TcpListener;
use tokio_util::task::TaskTracker;

use crate::app::{App, system_clock};
use crate::auth::{Auth, open_store};
use crate::config::{Config, DEFAULT_DATA_DIR, DEFAULT_LISTEN};
use crate::db::Db;
use crate::mail::Mailer;

const USAGE: &str = "usage: pagepulse <command>

  serve               run the server
  set-password        set the owner password; ends every session and disconnects AI assistants
  status              show whether a password is set, and the size of the database
  revoke-tokens       disconnect every AI assistant
  backup <file>       write a complete copy of the database to a new file

Settings are environment variables: see docs/setup.md.
";

pub static SERVICE: mcp_starter::ServiceInfo = mcp_starter::ServiceInfo {
    command: "pagepulse",
    display_name: "Pagepulse",
    env_prefix: "PAGEPULSE_",
    default_listen: DEFAULT_LISTEN,
    default_data_dir: DEFAULT_DATA_DIR,
    default_tz: "UTC",
    scope: "pagepulse",
    favicon: &[],
    home_page: "",
};

pub async fn run(args: Vec<String>, mut io: Io, getenv: Getenv) -> Outcome {
    match dispatch(&args, &mut io, &getenv).await {
        Ok(lease) => Outcome { code: 0, lease },
        Err(message) => {
            let _ = writeln!(io.stderr, "pagepulse: {message}");

            Outcome::code(1)
        }
    }
}

async fn dispatch(args: &[String], io: &mut Io, getenv: &Getenv) -> Result<Option<Lease>, String> {
    let words: Vec<&str> = args.iter().map(String::as_str).collect();

    if matches!(words[..], [] | ["help" | "--help" | "-h"]) {
        let _ = io.stdout.write_all(USAGE.as_bytes());

        return Ok(None);
    }

    let config = Config::load(&|name| getenv(name))?;
    let store = || open_store(&config.data_dir);

    match words[..] {
        ["serve"] => return serve_until_stopped(config, io).await.map(Some),
        ["set-password"] => set_password(io, &store()?).await?,
        ["revoke-tokens"] => revoke_tokens(io, &store()?).await?,
        ["status"] => {
            let state = store()?
                .read(|state| oauth_status(state, jiff::Timestamp::now()))
                .await
                .map_err(|error| error.to_string())?;
            let size = std::fs::metadata(config.data_dir.join("pagepulse.db")).map_or(0, |file| file.len());
            let _ = writeln!(io.stdout, "{state}Database: {:.1} MB", size as f64 / (1 << 20) as f64);
        }
        ["backup", file] => backup(&config, Path::new(file))?,
        _ => return Err(format!("unknown command\n\n{USAGE}")),
    }

    Ok(None)
}

/// A consistent copy, also while the server runs. Refuses a file that exists.
fn backup(config: &Config, file: &Path) -> Result<(), String> {
    if file.exists() {
        return Err(format!("{} exists already", file.display()));
    }

    let source = config.data_dir.join("pagepulse.db");
    let connection = rusqlite::Connection::open_with_flags(&source, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| format!("{}: {error}", source.display()))?;

    connection.execute("VACUUM INTO ?1", [file.to_string_lossy()]).map_err(|error| error.to_string())?;

    Ok(())
}

async fn serve_until_stopped(config: Config, io: &mut Io) -> Result<Lease, String> {
    let store = open_store(&config.data_dir)?;
    // One server for each data directory.
    let lease = Lease::acquire(&store, &SERVICE).map_err(|error| error.to_string())?;
    let db = Db::open(&config.data_dir).map_err(|error| format!("database: {error}"))?;
    let app = Arc::new(App {
        db,
        auth: Auth::new(store),
        limits: Default::default(),
        mailer: config.smtp.clone().map_or(Mailer::Off, Mailer::Smtp),
        clock: system_clock(),
        errors: Default::default(),
        config,
    });
    let listener = TcpListener::bind(&app.config.listen)
        .await
        .map_err(|error| format!("listen on {}: {error}", app.config.listen))?;
    let shutdown = shutdown_on_signals()?;
    let work = Work::new(TaskTracker::new());
    let router = crate::server::router(app.clone());
    let _ = writeln!(io.stderr, "pagepulse listening on {}", app.config.listen);

    work.tracker().spawn(crate::server::schedule(app, shutdown.clone()));
    serve(work, listener, router, ServerOptions::default(), shutdown).await;

    Ok(lease)
}
