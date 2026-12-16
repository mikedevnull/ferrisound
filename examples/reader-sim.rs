//! Simulates a tag reader from the command line, following docs/reader-protocol.md.
//!
//!   cargo run --example reader-sim -- --token fs_...
//!   cargo run --example reader-sim -- --url http://ferrisound.local:8080
//!
//! Token and URL can also come from the environment (or `.env`):
//! `FERRISOUND_READER_TOKEN` and `FERRISOUND_READER_URL`. Flags win.
//!
//! On startup it checks the URL and token like a real reader would, see
//! "Checking the settings" in the protocol. Type `help` at the prompt for the
//! commands.

use std::io::{BufRead, Write};
use std::time::{Duration, Instant};

use tokio::sync::watch;

const DEFAULT_URL: &str = "http://localhost:8080";
const HEARTBEAT: Duration = Duration::from_secs(30);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_BACKOFF: Duration = Duration::from_secs(16);

/// Predefined tags, selected by their number, so you don't have to type UIDs.
const PRESETS: [&str; 9] = [
    "F5000001", "F5000002", "F5000003", "F5000004", "F5000005", "F5000006", "F5000007", "F5000008",
    "F5000009",
];

const HELP: &str = "\
Commands:
  <1-9>            insert preset tag (shortcut for `insert <n>`)
  insert <tag>     insert a tag: preset 1-9 or a hex UID like 04E19C77 / 04:e1:9c:77
  eject            remove the tag
  offline          stop all requests, as if the network was down
  online           resume requests (sends the current state right away)
  status           show the reader state and the last report
  tags             list the preset tags
  help             show this help
  quit             exit (Ctrl-D works too)";

/// What the reader would see and do. The REPL writes it, the reporter reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ReaderState {
    tag: Option<String>,
    online: bool,
}

#[derive(Clone, Debug, Default)]
struct LastReport {
    at: Option<Instant>,
    tag: Option<String>,
    outcome: String,
}

fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    let (url, token) = parse_args()?;
    let base = url.trim_end_matches('/');
    let endpoint = format!("{base}/api/v1/reader/state");

    let (state_tx, state_rx) = watch::channel(ReaderState {
        tag: None,
        online: true,
    });
    let (report_tx, report_rx) = watch::channel(LastReport::default());

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()?;
    // A real reader keeps retrying an unreachable server; the simulator just
    // reports the result and starts anyway, so you can try both cases.
    println!(
        "Checking settings: {}",
        runtime.block_on(check_settings(base, &token))
    );
    runtime.spawn(reporter(endpoint.clone(), token, state_rx, report_tx));

    println!("Simulated reader for {endpoint}. Type `help` for commands.");
    repl(&state_tx, &report_rx)?;
    runtime.shutdown_timeout(Duration::from_millis(100));
    Ok(())
}

fn parse_args() -> anyhow::Result<(String, String)> {
    let mut url = std::env::var("FERRISOUND_READER_URL").ok();
    let mut token = std::env::var("FERRISOUND_READER_TOKEN").ok();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--url" => url = args.next(),
            "--token" => token = args.next(),
            "-h" | "--help" => {
                println!(
                    "Usage: reader-sim [--url URL] [--token TOKEN]\n\n\
                     Defaults: $FERRISOUND_READER_URL or {DEFAULT_URL}, $FERRISOUND_READER_TOKEN\n\n{HELP}"
                );
                std::process::exit(0);
            }
            other => anyhow::bail!("unknown argument `{other}`, try --help"),
        }
    }
    let token = token
        .filter(|t| !t.is_empty())
        .ok_or_else(|| anyhow::anyhow!("no token: pass --token or set FERRISOUND_READER_TOKEN"))?;
    Ok((url.unwrap_or_else(|| DEFAULT_URL.into()), token))
}

fn repl(
    state: &watch::Sender<ReaderState>,
    report: &watch::Receiver<LastReport>,
) -> anyhow::Result<()> {
    let stdin = std::io::stdin();
    let mut lines = stdin.lock().lines();
    loop {
        print!("reader> ");
        std::io::stdout().flush()?;
        let Some(line) = lines.next().transpose()? else {
            println!();
            return Ok(());
        };
        let mut words = line.split_whitespace();
        let (cmd, arg) = (words.next().unwrap_or(""), words.next());
        match (cmd, arg) {
            ("", _) => {}
            ("insert" | "i", Some(tag)) => insert(state, tag),
            (tag, None) if is_preset(tag) => insert(state, tag),
            ("eject" | "e" | "remove", None) => {
                state.send_modify(|s| s.tag = None);
                println!("tag removed");
            }
            ("offline" | "off", None) => {
                state.send_modify(|s| s.online = false);
                println!("offline: no requests until `online`");
            }
            ("online" | "on", None) => state.send_modify(|s| s.online = true),
            ("status" | "s", None) => print_status(&state.borrow(), &report.borrow()),
            ("tags", None) => {
                for (i, uid) in PRESETS.iter().enumerate() {
                    println!("  {}  {uid}", i + 1);
                }
            }
            ("help" | "h" | "?", None) => println!("{HELP}"),
            ("quit" | "q" | "exit", None) => return Ok(()),
            _ => println!("unknown command `{line}`, try `help`"),
        }
    }
}

fn is_preset(s: &str) -> bool {
    matches!(s.parse::<usize>(), Ok(1..=9)) && s.len() == 1
}

fn insert(state: &watch::Sender<ReaderState>, input: &str) {
    match parse_tag(input) {
        Ok(uid) => {
            println!("tag {uid} inserted");
            state.send_modify(|s| s.tag = Some(uid));
        }
        Err(e) => println!("{e}"),
    }
}

/// A preset number, or a hex UID of 1 to 16 bytes (case and `:` ignored).
fn parse_tag(input: &str) -> Result<String, String> {
    if is_preset(input) {
        let n: usize = input.parse().expect("checked by is_preset");
        return Ok(PRESETS[n - 1].to_string());
    }
    let hex: String = input.chars().filter(|c| *c != ':').collect();
    let valid = hex.len().is_multiple_of(2)
        && (2..=32).contains(&hex.len())
        && hex.chars().all(|c| c.is_ascii_hexdigit());
    if valid {
        Ok(hex.to_ascii_uppercase())
    } else {
        Err(format!(
            "`{input}` is neither a preset (1-9) nor a hex UID of 1 to 16 bytes"
        ))
    }
}

fn print_status(state: &ReaderState, last: &LastReport) {
    println!("  tag:     {}", state.tag.as_deref().unwrap_or("none"));
    println!(
        "  network: {}",
        if state.online { "online" } else { "offline" }
    );
    match last.at {
        Some(at) => println!(
            "  last report: tag={} -> {} ({}s ago)",
            last.tag.as_deref().unwrap_or("null"),
            last.outcome,
            at.elapsed().as_secs()
        ),
        None => println!("  last report: none yet"),
    }
}

/// The setup check from the protocol: is this a compatible ferrisound server,
/// and does it accept the token? Returns the result as a message.
async fn check_settings(base: &str, token: &str) -> String {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .expect("failed to build HTTP client");

    let info = match client.get(format!("{base}/api/info")).send().await {
        Ok(res) if res.status() == reqwest::StatusCode::OK => {
            res.json::<serde_json::Value>().await.ok()
        }
        Ok(_) => None,
        Err(e) => return format!("server not reachable ({e})"),
    };
    let Some(info) = info.filter(|info| info["service"] == "ferrisound") else {
        return "wrong URL: not a ferrisound server, or ferrisound older than 0.2".into();
    };
    let supported = info["api"]
        .as_array()
        .is_some_and(|api| api.contains(&serde_json::json!(1)));
    if !supported {
        return format!(
            "server version {} is incompatible: it doesn't speak reader API 1",
            info["version"]
        );
    }

    let res = match client
        .get(format!("{base}/api/v1/reader/me"))
        .bearer_auth(token)
        .send()
        .await
    {
        Ok(res) => res,
        Err(e) => return format!("server not reachable ({e})"),
    };
    match res.status() {
        reqwest::StatusCode::OK => match res.json::<serde_json::Value>().await {
            Ok(me) => format!(
                "all good, connected as {}",
                me["label"].as_str().unwrap_or("?")
            ),
            Err(e) => format!("unexpected answer from the server ({e})"),
        },
        reqwest::StatusCode::UNAUTHORIZED => "token rejected: missing or invalid".into(),
        reqwest::StatusCode::FORBIDDEN => "token known but not allowed".into(),
        status => format!("unexpected answer from the server ({status})"),
    }
}

/// Sends the state on every change and every 30 seconds, retrying with
/// backoff after temporary failures, as described in the protocol.
async fn reporter(
    endpoint: String,
    token: String,
    mut state: watch::Receiver<ReaderState>,
    report: watch::Sender<LastReport>,
) {
    let client = reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .build()
        .expect("failed to build HTTP client");
    let mut backoff = Duration::from_secs(1);
    let mut previous: Option<Option<String>> = None;

    loop {
        // Mark the current state as seen, so `changed()` below only wakes up
        // for changes made while the request is running or we're waiting.
        let current = state.borrow_and_update().clone();
        if !current.online {
            if state.changed().await.is_err() {
                return;
            }
            continue;
        }

        let result = client
            .put(&endpoint)
            .bearer_auth(&token)
            .json(&serde_json::json!({ "tag": current.tag }))
            .send()
            .await;

        let (outcome, temporary) = match result {
            Ok(res) if res.status().is_server_error() => (res.status().to_string(), true),
            Ok(res) => (res.status().to_string(), false),
            Err(e) if e.is_timeout() => ("timeout".to_string(), true),
            Err(e) => (format!("no connection ({e})"), true),
        };

        // Keep the prompt quiet: only mention state changes and problems,
        // not successful heartbeats.
        let changed = previous.as_ref() != Some(&current.tag);
        let ok = outcome.starts_with("204");
        if changed || !ok {
            let tag = current.tag.as_deref().unwrap_or("null");
            println!("\r[sent tag={tag} -> {outcome}]");
            print!("reader> ");
            let _ = std::io::stdout().flush();
        }
        previous = Some(current.tag.clone());
        report.send_replace(LastReport {
            at: Some(Instant::now()),
            tag: current.tag,
            outcome,
        });

        let wait = if temporary {
            let wait = backoff;
            backoff = if backoff >= MAX_BACKOFF {
                HEARTBEAT
            } else {
                backoff * 2
            };
            wait
        } else {
            backoff = Duration::from_secs(1);
            HEARTBEAT
        };

        tokio::select! {
            _ = tokio::time::sleep(wait) => {}
            res = state.changed() => if res.is_err() { return; },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_presets_and_uids() {
        assert_eq!(parse_tag("1").unwrap(), "F5000001");
        assert_eq!(parse_tag("9").unwrap(), "F5000009");
        assert_eq!(parse_tag("04:e1:9c:77").unwrap(), "04E19C77");
        assert_eq!(parse_tag("0a").unwrap(), "0A");
        assert!(parse_tag("0").is_err());
        assert!(parse_tag("abc").is_err());
        assert!(parse_tag("zz").is_err());
        assert!(parse_tag(&"00".repeat(17)).is_err());
    }
}
