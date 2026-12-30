//! Settings from the environment, all under `PAGEPATROL_`.

use std::path::PathBuf;

use jiff::tz::TimeZone;

pub const DEFAULT_LISTEN: &str = "127.0.0.1:8090";
pub const DEFAULT_DATA_DIR: &str = "/var/lib/pagepatrol";
const DEFAULT_MAX_DB_MB: u64 = 1024;
/// As in the old PagePulse: this website calls the older routes without its name.
const DEFAULT_SITE: &str = "risanb.com";
/// Of two companies, so that one of them can be down.
const ONLINE_ADDRESSES: [&str; 2] = ["https://one.one.one.one/", "https://dns.google/"];

#[derive(Clone)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub from: String,
    pub to: String,
}

#[derive(Clone)]
pub struct Config {
    pub listen: String,
    pub data_dir: PathBuf,
    /// The https origin, such as `https://stats.example.com`. Empty when not set: then the MCP server is off and
    /// emails have no links.
    pub public_url: String,
    /// Of the days in emails, and the default of the MCP reports.
    pub time_zone: TimeZone,
    pub time_zone_name: String,
    /// Above this size, errors are only counted: no new issues, no details.
    pub max_db_bytes: u64,
    /// The site of calls to the older routes that send none.
    pub default_site: String,
    /// None: no emails.
    pub smtp: Option<Smtp>,
    /// Asked when websites do not answer, to tell that from no internet here. Only tests change it.
    pub online_addresses: Vec<String>,
}

impl Config {
    pub fn load(getenv: &dyn Fn(&str) -> String) -> Result<Config, String> {
        let get = |name: &str| getenv(&format!("PAGEPATROL_{name}"));
        let or = |value: String, fallback: &str| {
            if value.is_empty() { fallback.to_string() } else { value }
        };
        let public_url = get("PUBLIC_URL");
        let is_origin = |raw: &str| {
            raw.starts_with("https://")
                && url::Url::parse(raw).is_ok_and(|url| url.origin().ascii_serialization() == raw)
        };

        if !public_url.is_empty() && !is_origin(&public_url) {
            return Err(format!(
                "PAGEPATROL_PUBLIC_URL {public_url:?} must be an https address without a path, such as https://stats.example.com"
            ));
        }

        let time_zone_name = or(get("TZ"), "UTC");
        let time_zone = TimeZone::get(&time_zone_name).map_err(|error| format!("PAGEPATROL_TZ: {error}"))?;
        let max_db_mb = match get("MAX_DB_MB").as_str() {
            "" => DEFAULT_MAX_DB_MB,
            text => text.parse().map_err(|_| "PAGEPATROL_MAX_DB_MB must be a whole number".to_string())?,
        };

        Ok(Config {
            listen: or(get("LISTEN"), DEFAULT_LISTEN),
            data_dir: PathBuf::from(or(get("DATA_DIR"), DEFAULT_DATA_DIR)),
            public_url,
            time_zone,
            time_zone_name,
            max_db_bytes: max_db_mb << 20,
            default_site: or(get("DEFAULT_SITE"), DEFAULT_SITE),
            smtp: smtp(&get)?,
            online_addresses: ONLINE_ADDRESSES.map(String::from).to_vec(),
        })
    }
}

/// All or nothing, so a half-filled mail setup is an error and not a silent "no emails".
fn smtp(get: &dyn Fn(&str) -> String) -> Result<Option<Smtp>, String> {
    let host = get("SMTP_HOST");

    if host.is_empty() {
        return Ok(None);
    }

    let need = |name: &str| match get(name) {
        value if value.is_empty() => Err(format!("PAGEPATROL_{name} is required with PAGEPATROL_SMTP_HOST")),
        value => Ok(value),
    };
    // In a file, because an environment is easy to print by accident.
    let file = need("SMTP_PASSWORD_FILE")?;
    let password =
        std::fs::read_to_string(&file).map_err(|error| format!("PAGEPATROL_SMTP_PASSWORD_FILE {file}: {error}"))?;
    let port = match get("SMTP_PORT").as_str() {
        "" => 465,
        text => text.parse().map_err(|_| "PAGEPATROL_SMTP_PORT must be a port number".to_string())?,
    };

    Ok(Some(Smtp {
        host,
        port,
        user: need("SMTP_USER")?,
        password: password.trim().to_string(),
        from: need("MAIL_FROM")?,
        to: need("MAIL_TO")?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(pairs: &[(&str, &str)]) -> Result<Config, String> {
        Config::load(&|name| {
            pairs.iter().find(|(key, _)| *key == name).map(|(_, value)| value.to_string()).unwrap_or_default()
        })
    }

    #[test]
    fn a_public_url_must_be_a_bare_https_origin() {
        for bad in ["http://a.com", "https://a.com/", "https://a.com/x", "a.com", "https://u@a.com", "https://"] {
            assert!(load(&[("PAGEPATROL_PUBLIC_URL", bad)]).is_err(), "{bad}");
        }

        assert!(load(&[("PAGEPATROL_PUBLIC_URL", "https://a.com:8443")]).is_ok());
        assert!(load(&[]).is_ok());
    }

    #[test]
    fn a_half_filled_mail_setup_is_an_error() {
        let error = load(&[("PAGEPATROL_SMTP_HOST", "smtp.example.com")]).err().unwrap();

        assert!(error.contains("SMTP_PASSWORD_FILE"), "{error}");
    }
}
