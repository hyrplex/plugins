//! `hyrplex-notify`: sends a message to the person's phone through ntfy.sh
//! when an agent needs them, finishes or fails.

use std::io::{BufRead, IsTerminal, Write};
use std::time::Duration;

use hyrplex_plugin_sdk::{Event, Plugin, args, refusal, serving};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Both in the plugin's data folder, which is where it runs.
const SETTINGS: &str = "settings.json";
const LAST_FAILURE: &str = "last-failure";

const USAGE: &str = "\
hyrplex notify                         what is set up, and whether ntfy.sh answers
hyrplex notify setup [--new]           connect your phone (--new: with a new topic)
hyrplex notify test                    send a test message
hyrplex notify set finished on|off     tell me when an agent finishes
hyrplex notify set after <minutes>     only when it worked at least this long
hyrplex notify set project on|off      name the project in messages";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
    server: String,
    /// Whoever knows it can read the messages: never logged.
    topic: String,
    finished: bool,
    after_minutes: u64,
    project: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            server: "https://ntfy.sh".into(),
            topic: String::new(),
            finished: true,
            after_minutes: 1,
            project: true,
        }
    }
}

impl Settings {
    /// `None` when nothing was saved yet.
    fn load() -> Result<Option<Settings>, String> {
        match std::fs::read_to_string(SETTINGS) {
            Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| {
                format!("its settings can't be read ({e}). Run hyrplex notify setup --new")
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("its settings can't be read ({e})")),
        }
    }

    /// The settings once there is a topic to send to.
    fn ready() -> Result<Option<Settings>, String> {
        Ok(Settings::load()?.filter(|s| !s.topic.is_empty()))
    }

    /// Written whole, for the person's account only.
    fn save(&self) -> Result<(), String> {
        let write = || -> std::io::Result<()> {
            // Its own name: two commands may save at once.
            let new = format!("{SETTINGS}.{}", std::process::id());
            let _ = std::fs::remove_file(&new);
            let mut open = std::fs::OpenOptions::new();
            open.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
            let mut f = open.open(&new)?;
            f.write_all(json!(self).to_string().as_bytes())?;
            f.sync_all()?;
            std::fs::rename(&new, SETTINGS)
        };
        write().map_err(|e| format!("its settings can't be saved ({e})"))
    }

    fn host(&self) -> &str {
        self.server.rsplit("//").next().unwrap_or(&self.server)
    }
}

/// 80 random bits in letters and digits that are hard to mistake: it may be
/// typed on a phone.
fn new_topic() -> Result<String, String> {
    const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
    let mut topic = "hyrplex".to_string();
    for (i, b) in bytes.iter().enumerate() {
        if i % 4 == 0 {
            topic.push('-');
        }
        topic.push(LETTERS[usize::from(b % 32)] as char);
    }
    Ok(topic)
}

#[derive(Debug, PartialEq)]
struct Message {
    title: String,
    body: String,
    urgent: bool,
}

/// What an event says to the person, or `None` when they didn't ask to hear
/// it.
fn message(s: &Settings, data: &Value) -> Option<Message> {
    let worked = data["workedMs"].as_u64();
    let child = data["child"] == true;
    let agent = data["agentName"].as_str().unwrap_or("An agent");
    let (what, urgent) = match data["state"].as_str()? {
        "needsYou" => {
            let what = match data["reason"].as_str() {
                Some("permission") => "asks for your permission",
                Some("question") => "has a question for you",
                Some("auth") => "needs you to sign in",
                _ => "needs you",
            };
            (what, true)
        }
        "failed" if !child => ("failed", true),
        "finished" if !child && s.finished => {
            // Told when it doesn't say how long it took.
            if worked.is_some_and(|ms| ms < s.after_minutes * 60_000) {
                return None;
            }
            ("finished", false)
        }
        _ => return None,
    };
    let project = data["project"].as_str().filter(|_| s.project);
    let time = worked.map(|ms| match ms / 60_000 {
        0 => "Worked for less than a minute".to_string(),
        1 => "Worked for 1 minute".to_string(),
        m if m < 120 => format!("Worked for {m} minutes"),
        m => format!("Worked for {} hours", m / 60),
    });
    let title = match project {
        Some(p) => format!("{p}: {agent} {what}"),
        None => format!("{agent} {what}"),
    };
    Some(Message {
        title,
        body: time.unwrap_or_else(|| "Open Hyrplex to see it".into()),
        urgent,
    })
}

fn agent() -> ureq::Agent {
    // Post-quantum key exchange isn't needed here, and the other provider
    // adds a C library to build.
    #[expect(deprecated)]
    let crypto = rustls::crypto::ring::default_provider();
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .http_status_as_error(false)
        // Followed, a message would become a request that sends nothing.
        .max_redirects(0)
        // The proxy Hyrplex gives it: its only way out.
        .proxy(ureq::Proxy::try_from_env())
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .unversioned_rustls_crypto_provider(crypto.into())
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .build(),
        )
        .build()
        .new_agent()
}

fn unreached(s: &Settings, e: &ureq::Error) -> String {
    let why = match e {
        // Hyrplex's own proxy couldn't connect: the person set none.
        ureq::Error::ConnectProxyFailed(_) | ureq::Error::Timeout(_) => {
            "check your connection".to_string()
        }
        e => e.to_string(),
    };
    format!("{} can't be reached ({why})", s.host())
}

fn ago(since: std::time::SystemTime) -> String {
    match since.elapsed().map_or(0, |d| d.as_secs() / 60) {
        0 => "less than a minute ago".into(),
        1 => "1 minute ago".into(),
        m if m < 120 => format!("{m} minutes ago"),
        m if m < 48 * 60 => format!("{} hours ago", m / 60),
        m => format!("{} days ago", m / (24 * 60)),
    }
}

fn answered(status: u16) -> Result<(), String> {
    match status {
        200..=299 => Ok(()),
        429 => Err("ntfy says too many messages were sent; try later".into()),
        s => Err(format!("ntfy answered with error {s}")),
    }
}

/// One try: an answer that was lost may have been sent.
fn send(s: &Settings, m: &Message) -> Result<(), String> {
    let body = json!({
        "topic": s.topic,
        "title": m.title,
        "message": m.body,
        "priority": if m.urgent { 4 } else { 3 },
    });
    let sent = agent()
        .post(&s.server)
        .header("content-type", "application/json")
        .send(body.to_string())
        .map_err(|e| unreached(s, &e))
        .and_then(|r| answered(r.status().as_u16()));
    let _ = match &sent {
        Ok(()) => std::fs::remove_file(LAST_FAILURE),
        Err(e) => std::fs::write(LAST_FAILURE, e),
    };
    sent
}

fn on_event(event: &Event) -> Result<(), String> {
    let Some(s) = Settings::ready()? else {
        return Ok(());
    };
    match message(&s, &event.data) {
        Some(m) => send(&s, &m),
        None => Ok(()),
    }
}

fn test(s: &Settings) -> Result<(), String> {
    let m = Message {
        title: "Hyrplex is connected".into(),
        body: "You'll hear when an agent needs you, finishes or fails.".into(),
        urgent: false,
    };
    send(s, &m)?;
    println!("Sent. It should be on your phone now.");
    Ok(())
}

/// Black on white whatever the terminal's colours, or some phones can't scan
/// it. Each character is two modules, one above the other.
fn qr(text: &str) -> Option<String> {
    let code = qrcode::QrCode::new(text.as_bytes()).ok()?;
    let width = code.width();
    let colors = code.to_colors();
    let dark = |x: usize, y: usize| {
        // Two empty modules around it.
        let (Some(x), Some(y)) = (x.checked_sub(2), y.checked_sub(2)) else {
            return false;
        };
        x < width && y < width && colors[y * width + x] == qrcode::Color::Dark
    };
    let mut out = String::new();
    for y in (0..width + 4).step_by(2) {
        for x in 0..width + 4 {
            let upper = if dark(x, y) { 30 } else { 97 };
            let lower = if dark(x, y + 1) { 40 } else { 107 };
            out.push_str(&format!("\x1b[{upper};{lower}m\u{2580}"));
        }
        out.push_str("\x1b[0m\n");
    }
    Some(out)
}

fn setup(new: bool) -> Result<(), String> {
    let mut s = match Settings::load() {
        Ok(s) => s.unwrap_or_default(),
        // A new topic is the way out of settings that can't be read.
        Err(_) if new => Settings::default(),
        Err(e) => return Err(e),
    };
    if new || s.topic.is_empty() {
        s.topic = new_topic()?;
        s.save()?;
    }
    let page = format!("{}/{}", s.server, s.topic);
    println!("1. Install the free ntfy app on your phone (App Store or Google Play).");
    println!("2. In the app, add a subscription to this topic:\n");
    println!("   {}\n", s.topic);
    if let Some(drawn) = qr(&page) {
        println!("{drawn}\n   Scan it to open the topic's page and copy the name.\n");
    }
    println!("Keep the topic to yourself: anyone who knows it can read the messages.");
    if s.project {
        println!("They name the agent and the project, never what the agent wrote.");
        println!("(Leave the project out with hyrplex notify set project off)");
    } else {
        println!("They name the agent, never the project or what the agent wrote.");
    }
    if !std::io::stdin().is_terminal() {
        return Ok(());
    }
    print!("\nPress Enter to send a test message. ");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    match std::io::stdin().lock().read_line(&mut line) {
        Ok(n) if n > 0 => test(&s),
        _ => Ok(()),
    }
}

fn status() -> Result<(), String> {
    let Some(s) = Settings::ready()? else {
        println!("Not set up yet. Run hyrplex notify setup");
        return Ok(());
    };
    println!(
        "Set up with {}. See the topic with hyrplex notify setup",
        s.host()
    );
    let finished = match (s.finished, s.after_minutes) {
        (false, _) => String::new(),
        (true, 0) => ", finishes".into(),
        (true, 1) => ", finishes after working a minute or longer".into(),
        (true, m) => format!(", finishes after working {m} minutes or longer"),
    };
    println!("Tells you when an agent needs you, fails{finished}.");
    if !s.project {
        println!("Messages leave out the project's name.");
    }
    match agent().get(format!("{}/v1/health", s.server)).call() {
        Ok(r) if r.status().is_success() => println!("{} answers.", s.host()),
        Ok(r) => println!("{} answered with error {}.", s.host(), r.status().as_u16()),
        Err(e) => println!("{}.", unreached(&s, &e)),
    }
    if let Ok(why) = std::fs::read_to_string(LAST_FAILURE) {
        let when = std::fs::metadata(LAST_FAILURE).and_then(|m| m.modified());
        let when = when.map(|t| format!(" ({})", ago(t))).unwrap_or_default();
        println!("The last message wasn't sent{when}: {why}.");
    }
    Ok(())
}

fn set(key: &str, value: &str) -> Result<(), String> {
    let mut s = Settings::load()?.unwrap_or_default();
    let switch = || match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("{key} is on or off")),
    };
    match key {
        "finished" => s.finished = switch()?,
        "project" => s.project = switch()?,
        "after" => {
            s.after_minutes = value
                .parse()
                .ok()
                .filter(|m| *m <= 24 * 60)
                .ok_or("after is a number of minutes, up to 1440")?;
        }
        _ => return Err(format!("there is no setting {key}\n\n{USAGE}")),
    }
    s.save()?;
    println!("Saved.");
    Ok(())
}

fn main() {
    let done = if serving() {
        Plugin::connect().and_then(|p| {
            p.serve_events(
                |call| Err(refusal("UNKNOWN", format!("no action {}", call.action))),
                |event| on_event(event).map_err(|e| refusal("NOT_SENT", e)),
            )
        })
    } else {
        let args = args();
        let words: Vec<&str> = args.iter().map(String::as_str).collect();
        match words[..] {
            [] | ["status"] => status(),
            ["setup"] => setup(false),
            ["setup", "--new"] => setup(true),
            ["test"] => match Settings::ready() {
                Ok(Some(s)) => test(&s),
                Ok(None) => Err("it isn't set up yet. Run hyrplex notify setup".into()),
                Err(e) => Err(e),
            },
            ["set", key, value] => set(key, value),
            ["help" | "--help" | "-h"] => {
                println!("{USAGE}");
                Ok(())
            }
            _ => Err(format!("that isn't a command of notify\n\n{USAGE}")),
        }
    };
    if let Err(e) = done {
        eprintln!("notify: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(s: &Settings, data: Value) -> Option<String> {
        message(s, &data).map(|m| format!("{} / {}", m.title, m.body))
    }

    /// What is told, and what it says.
    #[test]
    fn messages_tell_what_was_asked_for_and_no_more() {
        let s = Settings::default();
        let event = |state: &str, ms: u64, child: bool| {
            json!({"state": state, "agentName": "Claude Code", "project": "shop",
                "workedMs": ms, "child": child, "reason": "permission", "agent": "claude"})
        };
        assert_eq!(
            said(&s, event("needsYou", 500, true)).unwrap(),
            "shop: Claude Code asks for your permission / Worked for less than a minute"
        );
        assert_eq!(said(&s, event("finished", 59_999, false)), None);
        assert_eq!(
            said(&s, event("finished", 60_000, false)).unwrap(),
            "shop: Claude Code finished / Worked for 1 minute"
        );
        assert_eq!(said(&s, event("finished", 600_000, true)), None);
        assert_eq!(said(&s, event("failed", 600_000, true)), None);
        assert!(message(&s, &event("failed", 5, false)).unwrap().urgent);
        assert_eq!(said(&s, json!({"state": "something new"})), None);
        let quiet = Settings {
            finished: false,
            project: false,
            ..s
        };
        assert_eq!(said(&quiet, event("finished", 600_000, false)), None);
        assert_eq!(
            said(&quiet, event("failed", 7_200_000, false)).unwrap(),
            "Claude Code failed / Worked for 2 hours"
        );
    }

    #[test]
    fn topics_are_long_and_never_the_same() {
        let (a, b) = (new_topic().unwrap(), new_topic().unwrap());
        assert_ne!(a, b);
        assert_eq!(a.len(), "hyrplex-xxxx-xxxx-xxxx-xxxx".len());
        let ok = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        assert!(a.chars().all(ok), "{a}");
    }
}
