//! The HTTP side of the remote API: a `tiny_http` thread that accepts
//! requests, checks who is asking, reads a bounded body and parks each
//! command, with a reply channel, in the queue `remote_commands` drains.

use std::io::Read;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bevy::prelude::*;
use serde_json::{json, Value};

use super::guard;

/// How long the HTTP thread waits for the main thread to answer. A frame
/// normally takes milliseconds; a long `step` or a stalled window can take
/// longer, and the caller gets a 504 rather than hanging forever.
const REPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// [r25-site2] The wait for a read that must answer (`tiles`).
const PATIENT_REPLY_TIMEOUT: Duration = Duration::from_secs(60);
/// How long to wait for a command the main thread has already started
/// (a `step` of many days can run for a minute) or holds until a city is in.
const LONG_REPLY_TIMEOUT: Duration = Duration::from_secs(300);

/// One parked request: the parsed command, where the reply goes, and
/// whether it is still wanted ([`QUEUED`] until the main thread takes it,
/// [`HELD`] while that waits for a city to come in, [`CANCELLED`] if the
/// HTTP side gave up first).
pub(super) struct Pending {
    pub(super) cmd: Value,
    pub(super) reply: Sender<Reply>,
    pub(super) state: Arc<AtomicU8>,
}

const QUEUED: u8 = 0;
const TAKEN: u8 = 1;
const CANCELLED: u8 = 2;
const HELD: u8 = 3;

impl Pending {
    /// The main thread runs it now; false if it was withdrawn (a 504): running
    /// it would surprise a client that was told it did not run.
    pub(super) fn take(&self) -> bool {
        self.state.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |s| (s != CANCELLED).then_some(TAKEN)).is_ok()
    }

    /// [r38-load] The main thread has seen it, and it waits for the city on
    /// its way: the HTTP side waits with it.
    pub(super) fn hold(&self) {
        let _ = self.state.compare_exchange(QUEUED, HELD, Ordering::SeqCst, Ordering::SeqCst);
    }
}

/// Wait for a command's reply: `wait` for the main thread to see it, then
/// `long` while it is held or runs. Given up before it started, it is
/// withdrawn, so the caller can retry without it running twice.
fn await_reply(rx: &Receiver<Reply>, state: &AtomicU8, wait: Duration, long: Duration) -> Reply {
    let withdraw = |from: u8| state.compare_exchange(from, CANCELLED, Ordering::SeqCst, Ordering::SeqCst).is_ok();
    let gave_up = |error: &str| Reply { status: 504, body: json!({ "ok": false, "error": error }) };
    if let Ok(r) = rx.recv_timeout(wait) {
        return r;
    }
    if withdraw(QUEUED) {
        return gave_up("the game did not answer in time (frame stalled or window closing); the command was withdrawn and did not run");
    }
    if let Ok(r) = rx.recv_timeout(long) {
        return r;
    }
    if withdraw(HELD) {
        return gave_up("a city is still loading; the command was withdrawn and did not run");
    }
    // Taken just now, or still running.
    rx.recv_timeout(wait).unwrap_or_else(|_| gave_up("the command started but did not finish in time; it may still take effect"))
}

pub(super) struct Reply {
    pub(super) status: u16,
    pub(super) body: Value,
}

/// The main thread's end of the queue.
#[derive(Resource)]
pub(super) struct Inbox {
    /// `Receiver` is `Send` but not `Sync`; a resource must be both, so
    /// the mutex makes the compiler happy. Only `remote_commands` ever
    /// locks it, and only for the length of a non-blocking drain.
    rx: Mutex<Receiver<Pending>>,
    /// Requests queued and not yet taken: counted up before a send, down
    /// after the drain, so it is never below what the channel holds.
    waiting: Arc<AtomicUsize>,
}

/// The HTTP threads' end of the queue.
#[derive(Clone)]
pub(super) struct Queue {
    tx: Sender<Pending>,
    waiting: Arc<AtomicUsize>,
}

/// A new queue: the HTTP side and the main thread's side.
pub(super) fn queue() -> (Queue, Inbox) {
    let (tx, rx) = mpsc::channel();
    let waiting = Arc::new(AtomicUsize::new(0));
    (Queue { tx, waiting: waiting.clone() }, Inbox { rx: Mutex::new(rx), waiting })
}

impl Queue {
    /// Park a request; false if the app is shutting down.
    fn send(&self, p: Pending) -> bool {
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let sent = self.tx.send(p).is_ok();
        if !sent {
            self.waiting.fetch_sub(1, Ordering::SeqCst);
        }
        sent
    }
}

impl Inbox {
    /// Everything queued now, without blocking.
    pub(super) fn drain(&self) -> Vec<Pending> {
        let Ok(rx) = self.rx.lock() else { return Vec::new() };
        let batch: Vec<Pending> = rx.try_iter().collect();
        self.waiting.fetch_sub(batch.len(), Ordering::SeqCst);
        batch
    }
}

/// Run condition for `remote_commands`: a request is waiting (most frames
/// have none, and the command bundle borrows some 25 resources).
pub(super) fn inbox_waiting(inbox: Res<Inbox>) -> bool {
    inbox.waiting.load(Ordering::SeqCst) > 0
}

pub(super) fn serve(server: tiny_http::Server, tx: Queue, port: u16) {
    let in_flight = Arc::new(AtomicUsize::new(0));
    for req in server.incoming_requests() {
        // One thread per request, so a client that trickles its body holds
        // up only itself; capped, so a flood is answered 503 at once.
        if in_flight.fetch_add(1, Ordering::SeqCst) >= guard::MAX_IN_FLIGHT {
            in_flight.fetch_sub(1, Ordering::SeqCst);
            respond(req, Reply { status: 503, body: json!({ "ok": false, "error": "too many requests at once; retry" }) });
            continue;
        }
        let tx = tx.clone();
        // [fix/review-app] The slot goes back however the thread ends: a
        // panic in `handle` used to keep it, and after 16 of them every
        // request got a 503. (A failed spawn drops the closure, and the
        // guard with it.)
        let slot = Slot(in_flight.clone());
        let _ = std::thread::Builder::new().name("nd-remote-req".into()).spawn(move || {
            let _slot = slot;
            handle(req, &tx, port);
        });
    }
}

/// One of the `MAX_IN_FLIGHT` request slots, given back on drop.
struct Slot(Arc<AtomicUsize>);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

fn respond(req: tiny_http::Request, reply: Reply) {
    let text = reply.body.to_string();
    let header = tiny_http::Header::from_bytes(&b"Content-Type"[..], &b"application/json"[..]).expect("static header");
    let _ = req.respond(tiny_http::Response::from_string(text).with_status_code(reply.status).with_header(header));
}

/// One request, on its own thread: check who is asking (before reading the
/// body), read a bounded body, queue the command and wait for its reply.
fn handle(mut req: tiny_http::Request, tx: &Queue, port: u16) {
    // Owned copies: reading the body borrows the request mutably.
    let method = req.method().as_str().to_string();
    let url = req.url().split('?').next().unwrap_or("").to_string();
    let headers: Vec<(String, String)> = req.headers().iter().map(|h| (h.field.as_str().as_str().to_string(), h.value.as_str().to_string())).collect();
    if let Err((status, error)) = guard::check_headers(&method, &headers, port) {
        return respond(req, Reply { status, body: json!({ "ok": false, "error": error }) });
    }
    let cmd = match (method.as_str(), url.as_str()) {
        ("GET", "/status") | ("GET", "/status/") => Ok(json!({ "cmd": "status" })),
        ("GET", "/help") => Ok(json!({ "cmd": "help" })),
        ("POST", "/cmd") | ("POST", "/cmd/") | ("POST", "/") => read_body(&mut req),
        _ => Err((404, "use POST /cmd with a JSON body {\"cmd\": ...}, or GET /status".to_string())),
    };
    let reply = match cmd {
        Err((status, error)) => Reply { status, body: json!({ "ok": false, "error": error }) },
        Ok(cmd) => {
            // [r25-site2] `tiles` is asked right after a tile is bought,
            // while the game is still taking the land in (a frame of a
            // second or more on a big place): it waits for its list
            // instead of being withdrawn. It changes nothing, so a caller
            // who gave up loses nothing by its running late.
            let wait = if cmd.get("cmd").and_then(Value::as_str).is_some_and(|c| matches!(c, "tiles" | "land_tiles")) { PATIENT_REPLY_TIMEOUT } else { REPLY_TIMEOUT };
            let (reply_tx, reply_rx) = mpsc::channel();
            let state = Arc::new(AtomicU8::new(QUEUED));
            if !tx.send(Pending { cmd, reply: reply_tx, state: state.clone() }) {
                // The app is shutting down; the receiver is gone.
                return;
            }
            await_reply(&reply_rx, &state, wait, LONG_REPLY_TIMEOUT)
        }
    };
    respond(req, reply);
}

/// The body as JSON, at most [`guard::MAX_BODY`] bytes.
fn read_body(req: &mut tiny_http::Request) -> Result<Value, (u16, String)> {
    let too_big = || (413, format!("body larger than {} bytes", guard::MAX_BODY));
    if req.body_length().is_some_and(|n| n > guard::MAX_BODY) {
        return Err(too_big());
    }
    let mut body = Vec::new();
    req.as_reader().take(guard::MAX_BODY as u64 + 1).read_to_end(&mut body).map_err(|e| (400, format!("could not read body: {e}")))?;
    if body.len() > guard::MAX_BODY {
        return Err(too_big());
    }
    serde_json::from_slice::<Value>(&body).map_err(|e| (400, format!("body is not JSON: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [r38-load] A command held for a loading city outlives the short wait
    /// and is answered; one nobody took, or held past the long wait, is
    /// withdrawn and can no longer be taken.
    #[test]
    fn a_held_command_is_waited_for_and_an_unseen_one_withdrawn() {
        let ms = Duration::from_millis;
        let pending = || {
            let (reply, rx) = mpsc::channel();
            (Pending { cmd: json!({}), reply, state: Arc::new(AtomicU8::new(QUEUED)) }, rx)
        };
        let (p, rx) = pending();
        assert_eq!(await_reply(&rx, &p.state, ms(1), ms(1)).status, 504);
        assert!(!p.take(), "withdrawn");

        let (p, rx) = pending();
        p.hold();
        let state = p.state.clone();
        let city_in = std::thread::spawn(move || {
            std::thread::sleep(ms(50));
            assert!(p.take());
            let _ = p.reply.send(Reply { status: 200, body: json!({}) });
        });
        assert_eq!(await_reply(&rx, &state, ms(1), Duration::from_secs(20)).status, 200);
        city_in.join().unwrap();

        let (p, rx) = pending();
        p.hold();
        let r = await_reply(&rx, &p.state, ms(1), ms(1));
        assert!(r.status == 504 && r.body["error"].as_str().unwrap().contains("loading"), "{}", r.body);
        assert!(!p.take(), "withdrawn");
    }
}
