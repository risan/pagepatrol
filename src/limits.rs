//! Requests per minute and address, in a table that cannot grow past a fixed size.

use std::collections::HashMap;
use std::sync::Mutex;

const WINDOW_MS: i64 = 60_000;
/// More new addresses than the server can store views of in one minute. A full table takes about 2 MB.
const MAX_KEYS: usize = 65_536;

#[derive(Default)]
struct Window {
    started: i64,
    counts: HashMap<u64, u32>,
}

#[derive(Default)]
pub struct Limits(Mutex<Window>);

impl Limits {
    /// Counts one request of `ip` for `kind`, and tells whether it is still within `limit` a minute.
    pub fn allow(&self, kind: &str, ip: &str, limit: u32, now: i64) -> bool {
        let mut window = self.0.lock().unwrap();

        if now - window.started >= WINDOW_MS || now < window.started {
            window.started = now;
            // Gives the memory of a busy minute back.
            window.counts = HashMap::new();
        }

        let key = hash(kind, &network(ip));

        // A flood from very many addresses: new ones wait for the next minute, known ones keep their count.
        if window.counts.len() >= MAX_KEYS && !window.counts.contains_key(&key) {
            return false;
        }

        let count = window.counts.entry(key).or_default();

        *count += 1;

        *count <= limit
    }
}

fn hash(kind: &str, network: &str) -> u64 {
    use std::hash::{Hash, Hasher};

    let mut hasher = std::collections::hash_map::DefaultHasher::new();

    (kind, network).hash(&mut hasher);
    hasher.finish()
}

/// One IPv6 connection owns all addresses with the same first four groups, so it counts as one.
fn network(ip: &str) -> String {
    match ip.parse::<std::net::Ipv6Addr>() {
        Ok(address) if address.to_ipv4_mapped().is_none() => {
            address.segments()[..4].iter().map(|group| format!("{group:x}:")).collect()
        }
        _ => ip.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_per_kind_and_minute() {
        let limits = Limits::default();

        assert!(limits.allow("a", "1.1.1.1", 1, 0));
        assert!(!limits.allow("a", "1.1.1.1", 1, 59_999));
        assert!(limits.allow("b", "1.1.1.1", 1, 59_999));
        assert!(limits.allow("a", "1.1.1.2", 1, 59_999));
        assert!(limits.allow("a", "1.1.1.1", 1, 60_000));
    }

    #[test]
    fn an_ipv6_network_is_one_address() {
        let limits = Limits::default();

        assert!(limits.allow("a", "2001:db8:1:2::1", 1, 0));
        assert!(!limits.allow("a", "2001:db8:1:2:ffff::9", 1, 0));
        assert!(limits.allow("a", "2001:db8:1:3::1", 1, 0));
    }

    #[test]
    fn the_table_is_bounded() {
        let limits = Limits::default();

        for index in 0..MAX_KEYS {
            assert!(limits.allow("a", &format!("10.0.{}.{}", index / 256, index % 256), 5, 0));
        }

        assert!(!limits.allow("a", "192.0.2.1", 5, 0));
        assert!(limits.allow("a", "10.0.0.1", 5, 0));
    }
}
