//! Is there a newer release? The recorder asks GitHub about once a day and remembers the number; the window and the phone show it.
//! Nothing is downloaded, and only the recorder asks: the phone never goes to the internet for this.
use crate::work::{Shared, now};
use battery_core::pair::Version;
use battery_core::store::Store;
use std::sync::Arc;
use std::time::Duration;

/// Settings: the newest release that was seen; when GitHub was asked; "off"; the release whose note was closed.
pub const NEWEST: &str = "newest";
const ASKED: &str = "newest_asked";
pub const LOOK: &str = "newest_look";
pub const CLOSED: &str = "newest_closed";

const PAGE: &str = "https://github.com/naqoyqatsi83/battery-manager/releases";
const DAY: f64 = 86400.0;
/// Without an answer. There may be no internet for weeks: that is no error, and nobody has to know.
const AGAIN: f64 = 3600.0;

type Release = [u32; 3];

/// "0.8.0". Only numbers: what comes from outside is shown and becomes an address.
pub fn release(text: &str) -> Option<Release> {
    (!text.contains('-')).then(|| Version::from_text(&format!("0 {text}")))?.map(|v| v.release)
}

pub fn text([a, b, c]: Release) -> String {
    format!("{a}.{b}.{c}")
}

/// The page that says what is new, with the files.
pub fn page(r: Release) -> String {
    format!("{PAGE}/tag/v{}", text(r))
}

/// The address of the newest release leads to the page of that release, and its name is the number.
fn from_address(address: &str) -> Option<Release> {
    release(address.strip_prefix(PAGE)?.strip_prefix("/tag/v")?)
}

/// The newest one that is known, if somebody wants to know.
pub fn known(s: &Store) -> Option<Release> {
    wanted(s).then(|| release(&s.setting(NEWEST).ok()??)).flatten()
}

pub fn wanted(s: &Store) -> bool {
    s.setting(LOOK).ok().flatten().as_deref() != Some("off")
}

/// Is it time to ask? A clock that was wrong doesn't silence it forever.
fn time(asked: Option<f64>, now: f64) -> bool {
    asked.is_none_or(|t| now - t >= DAY || t > now)
}

fn ask() -> Option<Release> {
    // one answer of a few hundred bytes: the address is in its head. No cookies, and nothing about the user or this program's version
    // deprecated because it isn't safe against the quantum computers of the future. What is asked here is no secret, and the other
    // one needs a big C library
    #[allow(deprecated)]
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = ureq::tls::TlsConfig::builder().unversioned_rustls_crypto_provider(crypto);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(tls.build())
        .timeout_global(Some(Duration::from_secs(30)))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .https_only(true)
        .user_agent("battery-manager")
        .build()
        .into();
    let answer = agent.head(format!("{PAGE}/latest")).call().ok()?;
    from_address(answer.headers().get("location")?.to_str().ok()?)
}

/// For the recorder.
pub fn watch(s: &Shared) {
    let mut failed = None::<f64>;
    loop {
        // not at once: at login there is often no network yet
        std::thread::sleep(Duration::from_secs(60));
        let due = {
            let store = s.store();
            wanted(&store) && time(store.setting(ASKED).ok().flatten().and_then(|t| t.parse().ok()), now())
        };
        if !due || failed.is_some_and(|t| (0.0..AGAIN).contains(&(now() - t))) {
            continue;
        }
        let Some(r) = ask() else {
            failed = Some(now());
            continue;
        };
        failed = None;
        let store = s.store();
        if let Err(e) = store.set(NEWEST, &text(r)).and_then(|_| store.set(ASKED, &now().to_string())) {
            eprintln!("the newest release can't be remembered: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_release_of_this_program_counts() {
        assert_eq!(from_address("https://github.com/naqoyqatsi83/battery-manager/releases/tag/v0.10.0"), Some([0, 10, 0]));
        assert_eq!(page([0, 10, 0]), "https://github.com/naqoyqatsi83/battery-manager/releases/tag/v0.10.0");
        for wrong in [
            "",
            "https://github.com/naqoyqatsi83/battery-manager/releases",
            "https://github.com/naqoyqatsi83/battery-manager/releases/tag/v0.10",
            "https://github.com/naqoyqatsi83/battery-manager/releases/tag/v0.9.0-test.3",
            "https://github.com/naqoyqatsi83/battery-manager/releases/tag/v0.9.0/../../x",
            "https://example.com/naqoyqatsi83/battery-manager/releases/tag/v0.9.0",
            "https://github.com/login",
        ] {
            assert_eq!(from_address(wrong), None, "{wrong}");
        }
        assert!(release("0.10.0") > release("0.9.0"));
    }

    #[test]
    fn once_a_day() {
        assert!(time(None, 1e9) && time(Some(1e9 - DAY), 1e9) && time(Some(1e9 + 5.0), 1e9));
        assert!(!time(Some(1e9 - 100.0), 1e9));
    }

    #[test]
    fn switched_off_it_is_forgotten() {
        let s = Store::in_memory().unwrap();
        assert!(wanted(&s) && known(&s).is_none());
        s.set(NEWEST, "0.9.0").unwrap();
        assert_eq!(known(&s), Some([0, 9, 0]));
        s.set(LOOK, "off").unwrap();
        assert_eq!(known(&s), None);
        s.set(LOOK, "").unwrap();
        s.set(NEWEST, "nonsense").unwrap();
        assert_eq!(known(&s), None);
    }

    /// Needs the internet: cargo test -p battery-manager github -- --ignored
    #[test]
    #[ignore = "asks GitHub"]
    fn github_answers() {
        let r = ask().expect("an answer");
        println!("the newest release: {}", text(r));
        assert!(r >= [0, 8, 0]);
    }
}
