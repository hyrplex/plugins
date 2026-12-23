//! The Rust SDK for Hyrplex CLI plugins.
//!
//! A plugin is an executable Hyrplex starts fenced, in one of two
//! modes: run mode for `hyrplex <name> …` and serve mode, with
//! [`SERVE_ARG`](hyrplex_plugin_api::SERVE_ARG), for its actions and MCP
//! tools. Either way it gets its launch token on fd 3 and its connection
//! to the service ready made on fd 4 (`HYRPLEX_API=fd:4`); [`Plugin::connect`]
//! reads the one and says hello on the other.
//!
//! ```no_run
//! use hyrplex_plugin_sdk::{Plugin, serving};
//! let mut plugin = Plugin::connect().expect("hello");
//! if serving() {
//!     plugin.serve(|call| Ok(serde_json::json!({"echo": call.input}))).unwrap();
//! } else {
//!     println!("{}", plugin.call("plugin.self", serde_json::json!({})).unwrap());
//! }
//! ```

use std::io::{BufRead, BufReader, Read, Write};
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, mpsc};

pub use hyrplex_plugin_api::wire::{Event, Invoke, Refusal, Welcome};
use hyrplex_plugin_api::{API_FD, ENV_API, ENV_ID, SERVE_ARG, TOKEN_FD, limits, wire};
use serde_json::{Value, json};

/// Whether Hyrplex started this process in serve mode.
pub fn serving() -> bool {
    std::env::args().skip(1).any(|a| a == SERVE_ARG)
}

/// The arguments a person typed after `hyrplex <name>`, without the serve
/// flag.
pub fn args() -> Vec<String> {
    std::env::args()
        .skip(1)
        .filter(|a| a != SERVE_ARG)
        .collect()
}

/// A refusal with `code` and `message`.
pub fn refusal(code: &str, message: impl Into<String>) -> Refusal {
    Refusal {
        code: code.to_string(),
        message: message.into(),
    }
}

fn write_line(writer: &Mutex<Box<dyn Write + Send>>, line: &Value) -> Result<(), String> {
    let mut text = line.to_string();
    text.push('\n');
    let mut w = writer.lock().unwrap_or_else(|e| e.into_inner());
    w.write_all(text.as_bytes())
        .and_then(|_| w.flush())
        .map_err(|e| format!("the connection to Hyrplex failed: {e}"))
}

fn result_line(request_id: u64, answer: Result<Value, Refusal>) -> Value {
    let (ok, refusal) = match answer {
        Ok(v) => (Some(v), None),
        Err(r) => (None, Some(r)),
    };
    wire::notification(
        "result",
        json!(wire::Result {
            request_id,
            ok,
            refusal,
        }),
    )
}

/// A connected plugin.
pub struct Plugin {
    reader: BufReader<Box<dyn Read + Send>>,
    /// Shared with the thread that answers events.
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    /// The service's welcome: this plugin's id, launch, mode and principal.
    pub welcome: Welcome,
    next: u64,
}

impl Plugin {
    /// Reads the token on fd 3 and says hello on the connection on fd 4.
    #[cfg(unix)]
    pub fn connect() -> Result<Plugin, String> {
        use std::os::fd::FromRawFd;
        let id = std::env::var(ENV_ID)
            .map_err(|_| format!("{ENV_ID} isn't set: run this plugin through hyrplex"))?;
        let want = format!("fd:{API_FD}");
        if std::env::var(ENV_API).ok().as_deref() != Some(want.as_str()) {
            return Err(format!(
                "{ENV_API} isn't {want}: run this plugin through hyrplex"
            ));
        }
        // SAFETY: Hyrplex hands these two descriptors to the plugin and
        // nothing else in the process owns them; each is taken once.
        let mut token_pipe = unsafe { std::fs::File::from_raw_fd(TOKEN_FD) };
        let mut token = String::new();
        token_pipe
            .read_to_string(&mut token)
            .map_err(|e| format!("can't read the launch token on fd {TOKEN_FD}: {e}"))?;
        drop(token_pipe);
        let stream = unsafe { UnixStream::from_raw_fd(API_FD) };
        let writer = stream.try_clone().map_err(|e| e.to_string())?;
        Self::hello(Box::new(stream), Box::new(writer), &id, token.trim())
    }

    /// Says hello on a connection the caller made (tests, other transports).
    pub fn hello(
        reader: Box<dyn Read + Send>,
        writer: Box<dyn Write + Send>,
        id: &str,
        token: &str,
    ) -> Result<Plugin, String> {
        let mut p = Plugin {
            reader: BufReader::new(reader),
            writer: Arc::new(Mutex::new(writer)),
            welcome: Welcome {
                welcome: String::new(),
                version: String::new(),
                plugin: wire::WelcomePlugin {
                    id: id.to_string(),
                    launch: String::new(),
                    mode: String::new(),
                    principal: String::new(),
                },
            },
            next: 1,
        };
        p.send(&json!(wire::Hello {
            hello: wire::PROTOCOL.into(),
            version: "1.0".into(),
            client: format!("{}{id}", wire::CLIENT_PREFIX),
            token: token.to_string(),
        }))?;
        let line = p
            .read()?
            .ok_or("the service closed the connection at hello")?;
        if let Some(e) = line.get("error") {
            return Err(format!(
                "{}: {}",
                e["code"].as_str().unwrap_or("ERROR"),
                e["message"].as_str().unwrap_or("")
            ));
        }
        p.welcome = serde_json::from_value(line).map_err(|e| format!("a bad welcome: {e}"))?;
        Ok(p)
    }

    fn send(&mut self, line: &Value) -> Result<(), String> {
        write_line(&self.writer, line)
    }

    fn read(&mut self) -> Result<Option<Value>, String> {
        let mut buf = Vec::new();
        let n = (&mut self.reader)
            .take(limits::MESSAGE_MAX as u64 + 1)
            .read_until(b'\n', &mut buf)
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(None);
        }
        serde_json::from_slice(&buf)
            .map(Some)
            .map_err(|e| format!("a bad line from Hyrplex: {e}"))
    }

    /// Sends a request and waits for its answer; notifications that arrive
    /// meanwhile are dropped (run mode gets none).
    fn request(&mut self, method: &str, params: Value) -> Result<Result<Value, Refusal>, String> {
        let id = self.next;
        self.next += 1;
        self.send(&wire::request(id, method, params))?;
        loop {
            let line = self.read()?.ok_or("Hyrplex closed the connection")?;
            if line["id"] != json!(id) {
                continue;
            }
            if let Some(e) = line.get("error") {
                return Ok(Err(refusal(
                    e["code"].as_str().unwrap_or("ERROR"),
                    e["message"].as_str().unwrap_or(""),
                )));
            }
            return Ok(Ok(line.get("result").cloned().unwrap_or(Value::Null)));
        }
    }

    /// Calls a service action its grant names.
    pub fn call(&mut self, action: &str, input: Value) -> Result<Value, Refusal> {
        self.request("call", json!({"action": action, "input": input}))
            .unwrap_or_else(|e| Err(refusal("PLUGIN_FAILED", e)))
    }

    /// Serve mode: declares readiness, then answers each `invoke` with
    /// `handler` until `shutdown` or the connection closes. Calls are
    /// answered one at a time; a `cancel` for one already answered is
    /// ignored.
    pub fn serve(
        self,
        handler: impl FnMut(&Invoke) -> Result<Value, Refusal>,
    ) -> Result<(), String> {
        self.serve_events(handler, |_| Ok(()))
    }

    /// [`Plugin::serve`] for a plugin that subscribes to events. `on_event`
    /// runs on a thread of its own, one event at a time, so a slow one (a
    /// message sent over the network) never holds up a call, nor a long call
    /// an event.
    pub fn serve_events(
        mut self,
        mut handler: impl FnMut(&Invoke) -> Result<Value, Refusal>,
        mut on_event: impl FnMut(&Event) -> Result<(), Refusal> + Send + 'static,
    ) -> Result<(), String> {
        let id = self.next;
        self.next += 1;
        self.send(&wire::request(id, "plugin.serve", json!({})))?;
        let writer = self.writer.clone();
        let (events, waiting) = mpsc::channel::<Event>();
        let answering = std::thread::spawn(move || {
            for event in waiting {
                let handled =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| on_event(&event)));
                // As a panic in a call's handler ends the plugin.
                let Ok(answer) = handled else {
                    std::process::exit(101);
                };
                let line = result_line(event.request_id, answer.map(|()| json!({})));
                if write_line(&writer, &line).is_err() {
                    return;
                }
            }
        });
        let writer = self.writer.clone();
        let (calls, next) = mpsc::channel::<Invoke>();
        let reading = std::thread::spawn(move || self.route(calls, events));
        for call in next {
            write_line(&writer, &result_line(call.request_id, handler(&call)))?;
        }
        let ended = reading.join().unwrap_or(Ok(()));
        // The event being handled is finished; Hyrplex allows it 2 s.
        let _ = answering.join();
        ended
    }

    /// Reads until `shutdown` or the connection closes, handing each message
    /// to the thread that answers it.
    fn route(
        mut self,
        calls: mpsc::Sender<Invoke>,
        events: mpsc::Sender<Event>,
    ) -> Result<(), String> {
        while let Some(line) = self.read()? {
            if line.get("id").is_some() {
                if let Some(e) = line.get("error") {
                    return Err(format!(
                        "{}: {}",
                        e["code"].as_str().unwrap_or("ERROR"),
                        e["message"].as_str().unwrap_or("")
                    ));
                }
                continue;
            }
            match line["method"].as_str().unwrap_or("") {
                "invoke" => {
                    if let Ok(call) = serde_json::from_value(line["params"].clone()) {
                        let _ = calls.send(call);
                    }
                }
                "event" => {
                    if let Ok(event) = serde_json::from_value(line["params"].clone()) {
                        let _ = events.send(event);
                    }
                }
                "shutdown" => return Ok(()),
                // `cancel` and anything newer: nothing to do here.
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A call that takes long doesn't keep an event waiting: here the call
    /// is answered only once the event was.
    #[test]
    fn an_event_is_answered_during_a_call() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        ours.set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let mut service = BufReader::new(ours.try_clone().unwrap());
        let mut to = ours;
        let mut line = move || {
            let mut text = String::new();
            service.read_line(&mut text).unwrap();
            serde_json::from_str::<Value>(&text).unwrap()
        };
        let plugin = std::thread::spawn(move || {
            let writer = theirs.try_clone().unwrap();
            let p = Plugin::hello(Box::new(theirs), Box::new(writer), "a.b", "t").unwrap();
            let (heard, told) = mpsc::channel();
            p.serve_events(
                move |_| {
                    told.recv_timeout(Duration::from_secs(8))
                        .map(|()| json!("after the event"))
                        .map_err(|_| refusal("STUCK", "no event during the call"))
                },
                move |_| {
                    let _ = heard.send(());
                    Ok(())
                },
            )
        });
        assert_eq!(line()["token"], "t");
        let welcome = json!({"welcome": wire::PROTOCOL, "version": "1", "plugin":
            {"id": "a.b", "launch": "l", "mode": "serve", "principal": "person"}});
        let invoke = json!({"requestId": 1, "action": "slow", "input": {},
            "principal": "person", "deadlineMs": 60_000});
        let event = json!({"requestId": 2, "type": "agents.state", "scope": {}, "revision": 1,
            "atMs": 1, "data": {}, "deadlineMs": 30_000});
        for l in [
            welcome,
            wire::notification("invoke", invoke),
            wire::notification("event", event),
        ] {
            writeln!(to, "{l}").unwrap();
        }
        assert_eq!(line()["method"], "plugin.serve");
        let mut answers = [line(), line()];
        answers.sort_by_key(|a| a["params"]["requestId"].as_u64());
        assert_eq!(answers[0]["params"]["ok"], "after the event", "{answers:?}");
        assert_eq!(answers[1]["params"]["requestId"], 2);
        writeln!(to, "{}", wire::notification("shutdown", json!({}))).unwrap();
        plugin.join().unwrap().unwrap();
    }
}
