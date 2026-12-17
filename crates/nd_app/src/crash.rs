//! [sweep-sim] Crash logs. A panic anywhere (the main thread, the autosave
//! writer, the remote API) writes its message, where it happened, a
//! backtrace and what the game was doing (the frame, the sim's day and
//! tick, the last save or load) to `saves/crash.log`, keeping the last
//! few as `crash.1.log` .. `crash.4.log`. Rust's default panic output
//! still goes to stderr as before.
//!
//! A failed allocation does not panic: the standard library prints
//! "memory allocation of N bytes failed" and aborts. The global allocator
//! here passes every call through to the system's and, when one fails,
//! lets go of a reserve held back for this, writes the crash log (size and
//! context; a backtrace when there is room for one) and returns the
//! failure as before, so the process still aborts the usual way.
//!
//! [r39-crash] A lost graphics device or a graphics error (`on_render_error`)
//! ends the game too, and the same way: the log, the city in a rescue save
//! at once, and a note ([`NOTE_FILE`]) the next start shows the player: why
//! the window went away and which save to go on from.

use bevy::prelude::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};
use std::sync::Mutex;

/// [r39-crash] What the next start tells the player about the last game's
/// end, beside the saves; read once and deleted ([`last_time`]).
const NOTE_FILE: &str = "crash_note.txt";
/// Logs kept: `crash.log` and this many older ones.
const KEEP: usize = 4;
/// Failures written into one crash's log, the first on top.
const FOLLOWED: u64 = 8;
/// Memory held back so the crash log can be written when memory runs out.
const RESERVE: usize = 2 << 20;

static FRAME: AtomicU64 = AtomicU64::new(0);
static TICK: AtomicU64 = AtomicU64::new(u64::MAX);
static LAST_IO: Mutex<Option<String>> = Mutex::new(None);
static RESERVE_PTR: AtomicPtr<u8> = AtomicPtr::new(std::ptr::null_mut());
static IN_OOM: AtomicBool = AtomicBool::new(false);
static INSTALLED: AtomicBool = AtomicBool::new(false);
/// [r23-saves] A panic that was not contained happened (on any thread): the
/// game is going down, so the city is written as a rescue save when the
/// sim lets go of it (`SimCore`'s drop).
static CRASHED: AtomicBool = AtomicBool::new(false);

/// [r23-saves] Whether the game crashed this session (a panic not caught by
/// `contain`): a lost GPU device panics on the render thread, and the app
/// then exits with an error rather than unwinding the main thread.
pub fn crashed() -> bool {
    CRASHED.load(Ordering::SeqCst)
}

/// [r39-crash] Why the game is going down, in words (the first reason), and
/// whether its city has been to [`rescue`].
static WHY: Mutex<Option<&'static str>> = Mutex::new(None);
static RESCUED: AtomicBool = AtomicBool::new(false);

const GRAPHICS: &str = "The game closed because the graphics card stopped answering or ran out of memory.";
const MEMORY: &str = "The game closed because the computer ran out of memory.";
const ERROR: &str = "The game closed because of an error in it (details in saves/crash.log).";

/// Less commit than this left when the game goes down: that was why.
const SHORT: u64 = 400 << 20;

/// [r39-crash] The game is going down, for the first reason given: the note
/// for the next start (the city's rescue is added by [`rescue`]).
fn going_down(why: &'static str) {
    CRASHED.store(true, Ordering::SeqCst);
    let why = if crate::memory::commit_left().is_some_and(|b| b < SHORT) { MEMORY } else { why };
    if let Ok(mut w) = WHY.try_lock() {
        if w.is_none() {
            *w = Some(why);
            write_note(&log_dir(), why, None);
        }
    }
}

fn write_note(dir: &Path, why: &str, rescue: Option<&Path>) {
    let then = match rescue {
        Some(p) => format!("Your city was saved first: \"{}\" in the saved games.", crate::saves::slot_label(p)),
        None => "Go on from its newest autosave.".to_string(),
    };
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(NOTE_FILE), format!("{why} {then}"));
}

/// [r39-crash] The city on screen into a rescue save, once, as the game goes
/// down: as soon as a lost graphics device is known, else when the sim lets
/// go of it (`SimCore`'s drop).
pub fn rescue(world: &nd_sim::World) {
    if RESCUED.swap(true, Ordering::SeqCst) {
        return;
    }
    free_reserve();
    match crate::saves::write_rescue(world) {
        Some(p) => {
            eprintln!("rescue save written to {}", p.display());
            let why = WHY.lock().ok().and_then(|w| *w).unwrap_or(ERROR);
            write_note(&log_dir(), why, Some(&p));
        }
        None => eprintln!("no rescue save (an empty city, or it could not be written)"),
    }
}

/// [r39-crash] How the last game ended, if it crashed: for the title screen
/// and the message line.
pub fn last_time() -> Option<&'static str> {
    static LAST: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    LAST.get_or_init(|| take_note(&log_dir())).as_deref()
}

fn take_note(dir: &Path) -> Option<String> {
    let file = dir.join(NOTE_FILE);
    let text = std::fs::read_to_string(&file).ok()?;
    let _ = std::fs::remove_file(&file);
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

/// [r39-crash] The renderer failed (the device lost, its memory out, a call
/// refused): Bevy logs it and asks what to do. Going on cannot draw; the
/// city is saved before anything is taken down (taking down a lost device
/// can itself panic) and the game ends.
fn on_render_error(error: &bevy::render::error_handler::RenderError, main: &mut World, _render: &mut World) -> bevy::render::error_handler::RenderErrorPolicy {
    use bevy::render::error_handler::ErrorType;
    if !RESCUED.load(Ordering::SeqCst) {
        let body = format!("the renderer failed: {:?} {}\n\n{}", error.ty, error.description, context());
        write_last(&body);
        going_down(match error.ty {
            ErrorType::DeviceLost | ErrorType::OutOfMemory => GRAPHICS,
            // (A call of ours it would not take.)
            ErrorType::Validation | ErrorType::Internal => ERROR,
        });
        if let Some(sim) = main.get_resource::<crate::sim::Sim>() {
            rescue(&sim.world);
        }
    }
    main.write_message(AppExit::error());
    bevy::render::error_handler::RenderErrorPolicy::StopRendering
}

/// [r23-saves] The game's crash handling is on (`install` ran: the game,
/// not a unit test).
pub fn installed() -> bool {
    INSTALLED.load(Ordering::SeqCst)
}
/// [r16-crash] Where contained panics were logged this session.
static LOGGED_AT: Mutex<std::collections::BTreeSet<String>> = Mutex::new(std::collections::BTreeSet::new());

/// The system allocator, watched for failures (see the module notes). The
/// game's only `#[global_allocator]`: with the `heap-count` feature it also
/// feeds the counters in `memory::counting`.
pub struct CrashAlloc;

unsafe impl GlobalAlloc for CrashAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if p.is_null() {
            out_of_memory(layout.size());
        } else {
            #[cfg(feature = "heap-count")]
            crate::memory::counting::alloc(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if p.is_null() {
            out_of_memory(layout.size());
        } else {
            #[cfg(feature = "heap-count")]
            crate::memory::counting::alloc(layout.size());
        }
        p
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if p.is_null() {
            out_of_memory(new_size);
        } else {
            #[cfg(feature = "heap-count")]
            {
                crate::memory::counting::free(layout.size());
                crate::memory::counting::alloc(new_size);
            }
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        #[cfg(feature = "heap-count")]
        crate::memory::counting::free(layout.size());
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: CrashAlloc = CrashAlloc;

fn reserve_layout() -> Layout {
    Layout::from_size_align(RESERVE, 16).expect("a valid layout")
}

/// An allocation of `size` bytes failed: free the reserve, write the log
/// (once; a failure while writing it is not logged again).
fn out_of_memory(size: usize) {
    if !INSTALLED.load(Ordering::Relaxed) || IN_OOM.swap(true, Ordering::SeqCst) {
        return;
    }
    free_reserve();
    going_down(MEMORY);
    let mut text = format!("memory allocation of {size} bytes ({:.1} MiB) failed\n", size as f64 / 1048576.0);
    text += &context();
    // Symbolising a backtrace takes memory of its own: only when the
    // failed request was a big one (there is likely room for small ones).
    if size >= 1 << 20 {
        text += &format!("\nbacktrace:\n{}\n", std::backtrace::Backtrace::force_capture());
    }
    write_last(&text);
}

fn free_reserve() {
    let r = RESERVE_PTR.swap(std::ptr::null_mut(), Ordering::SeqCst);
    if !r.is_null() {
        unsafe { System.dealloc(r, reserve_layout()) };
    }
}

/// What the game was doing: the frame, the sim's clock, the last save or
/// load.
fn context() -> String {
    let frame = FRAME.load(Ordering::Relaxed);
    let tick = TICK.load(Ordering::Relaxed);
    let clock = if tick == u64::MAX { "not started".to_string() } else { format!("day {} {:02}:{:02} (tick {tick})", tick / 1440 + 1, tick % 1440 / 60, tick % 60) };
    let io = LAST_IO.try_lock().ok().and_then(|g| g.clone()).unwrap_or_else(|| "none yet".to_string());
    let mb = |b: u64| b >> 20;
    let left = crate::memory::commit_left().map_or_else(|| "unknown".to_string(), |b| format!("{} MB", mb(b)));
    let used = mb(crate::memory::process_memory().2 as u64);
    format!("frame: {frame}\nsim clock: {clock}\nlast save/load: {io}\nmemory: the game has {used} MB, {left} left to commit\n")
}

/// Where the logs go: beside the saves.
fn log_dir() -> PathBuf {
    PathBuf::from(crate::saves::DIR)
}

/// `crash.log`, or the `n`th older one.
fn log_path(dir: &Path, n: usize) -> PathBuf {
    if n == 0 { dir.join("crash.log") } else { dir.join(format!("crash.{n}.log")) }
}

/// Shift the older logs down one (dropping the oldest) and write `body`
/// as the new `crash.log`, headed by the time and the version.
/// [r39-crash] The log of what takes the game down. One crash is one file,
/// its first failure on top: a lost graphics device panics on thread after
/// thread, and each with a log of its own pushed the cause (and the older
/// crashes) out of the ones kept.
fn write_last(body: &str) {
    static WRITTEN: AtomicU64 = AtomicU64::new(0);
    match WRITTEN.fetch_add(1, Ordering::SeqCst) {
        0 => write_log(body),
        n if n < FOLLOWED => {
            if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(log_path(&log_dir(), 0)) {
                let _ = f.write_all(format!("\n\n=== and then ===\n{body}").as_bytes());
            }
        }
        _ => {}
    }
}

fn write_log(body: &str) {
    let dir = log_dir();
    let _ = std::fs::create_dir_all(&dir);
    rotate(&dir);
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let head = format!("HEIFUNG://CITY {} crash, unix time {secs}\n", env!("CARGO_PKG_VERSION"));
    if let Ok(mut f) = std::fs::File::create(log_path(&dir, 0)) {
        let _ = f.write_all(head.as_bytes());
        let _ = f.write_all(body.as_bytes());
        let _ = f.flush();
    }
    eprintln!("crash log written to {}", log_path(&dir, 0).display());
}

fn rotate(dir: &Path) {
    let _ = std::fs::remove_file(log_path(dir, KEEP));
    for n in (0..KEEP).rev() {
        let from = log_path(dir, n);
        if from.exists() {
            let _ = std::fs::rename(&from, log_path(dir, n + 1));
        }
    }
}

/// The panic's message, from its payload.
fn message(info: &std::panic::PanicHookInfo<'_>) -> String {
    let p = info.payload();
    p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| "(no message)".to_string())
}

/// The crash log for a panic.
fn panic_text(info: &std::panic::PanicHookInfo<'_>) -> String {
    let at = info.location().map_or_else(|| "unknown".to_string(), |l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
    let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
    format!("panic in thread '{thread}' at {at}:\n{}\n\n{}\nbacktrace:\n{}\n", message(info), context(), std::backtrace::Backtrace::force_capture())
}

/// Install the panic hook (the default output still goes to stderr) and
/// set the memory reserve aside. Call first thing in `main`.
pub fn install() {
    let r = unsafe { System.alloc(reserve_layout()) };
    RESERVE_PTR.store(r, Ordering::SeqCst);
    INSTALLED.store(true, Ordering::SeqCst);
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // [r15-polish] A panic `contain` catches is not a crash: one line
        // on stderr, no crash log. [r16-crash] One `contain_logged`
        // catches is our own bug the game survived: the crash log too.
        let mode = CONTAINING.with(|c| c.get());
        if mode != NOT {
            let at = info.location().map_or_else(|| "unknown".to_string(), |l| format!("{}:{}", l.file(), l.line()));
            eprintln!("contained panic at {at}: {}", message(info));
            // Once per place a session: a client repeating a bad call must
            // not rotate the real crash logs away.
            if mode == LOGGED && LOGGED_AT.lock().is_ok_and(|mut seen| seen.insert(at.clone())) {
                let what = WHAT.with(|w| w.get());
                write_log(&format!("contained ({what}): the game carried on
{}", panic_text(info)));
            }
            return;
        }
        // [r23-saves] A background writer the game outlives (its JoinHandle
        // reports the failure), [r39-crash] or a helper thread whose caller
        // handles it (`nd_sim::par::caught`): logged, but not a crash, so no
        // rescue save.
        if !crash_here() {
            write_log(&format!("survived (a background thread; the game carried on)
{}", panic_text(info)));
            default(info);
            return;
        }
        write_last(&panic_text(info));
        // (A buffer the device could not make panics when it is written to,
        // before the error itself is reported.)
        let graphics = info.location().is_some_and(|l| l.file().contains("wgpu"));
        going_down(if graphics { GRAPHICS } else { ERROR });
        default(info);
    }));
}

/// [r39-crash] A panic on this thread takes the game down: nothing here
/// contains it, and no thread that waits for this one does without it.
fn crash_here() -> bool {
    CONTAINING.with(|c| c.get()) == NOT && !nd_sim::par::caught()
}

/// How a panic on this thread is taken: a crash, contained quietly
/// (`contain`) or contained with a crash log (`contain_logged`).
const NOT: u8 = 0;
const QUIET: u8 = 1;
const LOGGED: u8 = 2;

thread_local! {
    /// Set while `contain` or `contain_logged` runs `f` on this thread.
    static CONTAINING: std::cell::Cell<u8> = const { std::cell::Cell::new(NOT) };
    /// What `contain_logged` was running, for its log.
    static WHAT: std::cell::Cell<&'static str> = const { std::cell::Cell::new("") };
}

/// [r15-polish] Run `f`, catching a panic in it instead of letting it
/// take the game down: for third-party code that can panic on a bad
/// device (gilrs, the gamepad library). `Err` holds the panic's message.
pub fn contain<R>(f: impl FnOnce() -> R) -> Result<R, String> {
    run_contained(QUIET, "", f)
}

/// [r16-crash] Run `f` (`what`: "a sim tick", "the remote command
/// \"inspect\"", ...), catching a panic in it: the panic is written to
/// the crash log as usual, marked contained, and `Err` holds its message
/// so the caller can carry on (keep the old city, refuse the command).
/// For our own code on the paths that must not take the game down: the
/// sim tick, loading a save, the remote API.
pub fn contain_logged<R>(what: &'static str, f: impl FnOnce() -> R) -> Result<R, String> {
    run_contained(LOGGED, what, f)
}

fn run_contained<R>(mode: u8, what: &'static str, f: impl FnOnce() -> R) -> Result<R, String> {
    let was = CONTAINING.with(|c| c.replace(mode));
    let was_what = WHAT.with(|w| w.replace(what));
    // [r39-crash] Threads `f` starts to help it are contained with it.
    let was_caught = nd_sim::par::set_caught(true);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    CONTAINING.with(|c| c.set(was));
    WHAT.with(|w| w.set(was_what));
    nd_sim::par::set_caught(was_caught);
    r.map_err(|p| p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_else(|| "(no message)".to_string()))
}

/// Note a save or load (`what` "saving", "loaded" and so on) for the next
/// crash log.
pub fn note_io(what: &str, path: &Path) {
    if let Ok(mut g) = LAST_IO.lock() {
        *g = Some(format!("{what} {} (frame {})", path.display(), FRAME.load(Ordering::Relaxed)));
    }
}

/// Count frames and keep the sim's clock for the crash log.
fn track(sim: Res<crate::sim::Sim>) {
    FRAME.fetch_add(1, Ordering::Relaxed);
    TICK.store(sim.world.clock.tick, Ordering::Relaxed);
}

pub struct CrashPlugin;

impl Plugin for CrashPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Last, track);
        app.insert_resource(bevy::render::error_handler::RenderErrorHandler(on_render_error));
        app.add_systems(Startup, |mut flags: ResMut<crate::ui::UiFlags>| {
            if let Some(n) = last_time() {
                warn!("the last game crashed: {n}");
                flags.message = n.to_string();
            }
        });
        // [r23-saves] `ND_TEST_PANIC=main|render|writer`: panic on that thread
        // `ND_TEST_PANIC_SECS` (default 20) seconds after start, to try the
        // rescue save; [r39-crash] `device`: lose the graphics device then
        // (the calls after it panic); `graphics`: only a graphics error.
        // Test instances only.
        if let Ok(which) = std::env::var("ND_TEST_PANIC") {
            let secs: f32 = std::env::var("ND_TEST_PANIC_SECS").ok().and_then(|v| v.trim().parse().ok()).unwrap_or(20.0);
            let at = std::time::Instant::now() + std::time::Duration::from_secs_f32(secs.max(0.0));
            let boom = move || {
                if std::time::Instant::now() >= at {
                    panic!("ND_TEST_PANIC: a test crash");
                }
            };
            if which == "writer" {
                // A background writer that panics once: the game carries on,
                // and quitting writes no rescue save.
                let fired = std::sync::atomic::AtomicBool::new(false);
                app.add_systems(Update, move || {
                    if std::time::Instant::now() >= at && !fired.swap(true, Ordering::SeqCst) {
                        let _ = std::thread::Builder::new().name("nd-test-writer".into()).spawn(|| {
                            nd_sim::par::set_caught(true);
                            panic!("ND_TEST_PANIC: a test writer panic");
                        });
                    }
                });
            } else if which == "device" || which == "graphics" {
                if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
                    render.add_systems(bevy::render::Render, (move |device: Res<bevy::render::renderer::RenderDevice>, mut done: Local<bool>| {
                        if std::time::Instant::now() >= at && !std::mem::replace(&mut *done, true) {
                            if which == "device" {
                                device.wgpu_device().destroy();
                            } else {
                                // (Bigger than any device makes.)
                                let _ = device.create_buffer(&bevy::render::render_resource::BufferDescriptor { label: Some("ND_TEST_PANIC"), size: u64::MAX / 2, usage: bevy::render::render_resource::BufferUsages::COPY_DST, mapped_at_creation: false });
                            }
                        }
                    }).in_set(bevy::render::RenderSystems::PostCleanup));
                }
            } else if which == "render" {
                if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
                    render.add_systems(bevy::render::Render, boom);
                }
            } else {
                app.add_systems(Update, boom);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_contained_panic_is_caught() {
        assert_eq!(contain(|| 7), Ok(7));
        let v: Vec<u8> = Vec::new();
        let r = contain(|| v[0]);
        assert!(r.is_err_and(|m| m.contains("index out of bounds")));
        assert_eq!(CONTAINING.with(|c| c.get()), NOT);
        // [r16-crash] Logged containment nests inside a quiet one and
        // puts the outer mode back.
        let r = contain(|| contain_logged("a test", || -> u8 { panic!("boom") }));
        assert_eq!(r, Ok(Err("boom".to_string())));
        assert_eq!(CONTAINING.with(|c| c.get()), NOT);
    }

    /// [r39-crash] Helper threads whose panic somebody handles are not the
    /// game crashing: the alley trial (a panic is a no), and the threads a
    /// contained tick, load or command starts.
    #[test]
    fn a_helper_thread_is_contained_with_what_it_helps() {
        assert!(crash_here());
        assert!(nd_sim::parking_market::Verdict::ask(|| !crash_here()).wait(), "the alley trial");
        assert_eq!(contain_logged("a test", || nd_sim::par::beside(|| !crash_here(), || !crash_here())), Ok((true, true)));
        assert!(crash_here() && nd_sim::par::beside(crash_here, || ()).0, "and no longer after");
    }

    #[test]
    fn logs_rotate_keeping_the_last_few() {
        let dir = std::env::temp_dir().join(format!("nd_crash_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        for k in 0..(KEEP + 3) {
            rotate(&dir);
            std::fs::write(log_path(&dir, 0), format!("crash {k}")).unwrap();
        }
        assert_eq!(std::fs::read_to_string(log_path(&dir, 0)).unwrap(), format!("crash {}", KEEP + 2));
        assert_eq!(std::fs::read_to_string(log_path(&dir, KEEP)).unwrap(), "crash 2");
        assert!(!log_path(&dir, KEEP + 1).exists(), "only the last few");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// [r39-crash] The next start says once why the game went away and which
    /// save to go on from.
    #[test]
    fn the_next_start_tells_how_the_last_game_ended() {
        let dir = std::env::temp_dir().join(format!("nd_crash_note_{}", std::process::id()));
        assert_eq!(take_note(&dir), None);
        write_note(&dir, GRAPHICS, None);
        write_note(&dir, GRAPHICS, Some(Path::new("saves/rescue-000001700000-day9.ron")));
        let n = take_note(&dir).unwrap();
        assert!(n.contains("graphics card") && n.contains("\"Rescue save, day 9\""), "{n}");
        assert_eq!(take_note(&dir), None, "said once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_context_names_the_last_save_and_the_clock() {
        note_io("saving", Path::new("saves/x.ron"));
        TICK.store(1440 * 2 + 61, Ordering::Relaxed);
        let c = context();
        assert!(c.contains("saving saves/x.ron"), "{c}");
        assert!(c.contains("day 3 01:01"), "{c}");
    }
}
