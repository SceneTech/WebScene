//! Low-latency, trusted-document reference host. Never expose this to remote callers.
//! NDJSON in. Little-endian u32 length + RGBA pixels out, high bit for a console record.
use serde_json::Value;
use skia_safe::Color;
use std::{
    env,
    io::{self, BufRead, Read, Write},
    sync::{mpsc, Arc},
    thread,
    time::{Duration, Instant},
};
use webscene::{Engine, RuntimeOptions};
mod support;
use support::Document;

fn send(out: &mut impl Write, flag: u32, bytes: &[u8]) -> io::Result<()> {
    out.write_all(&(flag | bytes.len() as u32).to_le_bytes())?;
    out.write_all(bytes)?;
    out.flush()
}

// A busy JavaScript worker may never return from an event handler. It
// cannot be joined safely from a stuck engine. Limit this policy to the
// disposable helper and keep the supervisor independent of all native calls.
fn supervise(heartbeats: mpsc::Receiver<()>, timeout: Duration) -> bool {
    loop {
        match heartbeats.recv_timeout(timeout) {
            Ok(()) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return false,
            Err(mpsc::RecvTimeoutError::Timeout) => return true,
        }
    }
}

const MAX_HTML: usize = 1 << 20;
// Six bytes for a JSON unicode escape of each single-byte character, plus
// the envelope. Subsequent control messages do not carry the document.
const MAX_OPEN: usize = 6 * MAX_HTML + 4096;
const MAX_INPUT: usize = 64 * 1024;

fn next_message(input: &mut impl BufRead, limit: usize) -> io::Result<Option<Value>> {
    let mut bytes = Vec::new();
    let n = input.take(limit as u64 + 1).read_until(b'\n', &mut bytes)?;
    if n == 0 {
        return Ok(None);
    }
    if n > limit {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "oversized message",
        ));
    }
    Ok(Some(serde_json::from_slice(&bytes)?))
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Keep a single readable build label in the executable. Packaging checks
    // these exact bytes without starting a helper or changing the wire format.
    std::hint::black_box(concat!(
        "WebScene.FrameStream/1/",
        env!("WEBSCENE_FRAME_IDENTITY"),
        "\0"
    ));
    let (tx, rx) = mpsc::sync_channel(64);
    thread::spawn(move || {
        let mut input = io::stdin().lock();
        let mut limit = MAX_OPEN;
        while let Ok(Some(command)) = next_message(&mut input, limit) {
            if tx.send(command).is_err() {
                break;
            }
            limit = MAX_INPUT;
        }
    });
    let config = rx.recv()?;
    let width = i32::try_from(config["width"].as_i64().ok_or("width")?)?;
    let height = i32::try_from(config["height"].as_i64().ok_or("height")?)?;
    let html = config["html"].as_str().ok_or("html")?;
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) || html.len() > MAX_HTML {
        return Err("invalid document".into());
    }
    // Declare before the engine so supervision also covers destruction.
    let (progress, heartbeats) = mpsc::sync_channel(1);
    thread::spawn(move || {
        if supervise(heartbeats, Duration::from_secs(15)) {
            // The JS worker may still be executing native code. Standard
            // exit runs atexit handlers and can unload V8 underneath it.
            unsafe extern "C" {
                fn _exit(status: i32) -> !;
            }
            // SAFETY: this is a dedicated child with no durable writes.
            // _exit terminates all threads without running native finalizers.
            unsafe { _exit(124) }
        }
    });
    let mut next_probe = Instant::now();
    let mut options =
        RuntimeOptions::new(env::var_os("WEBSCENE_NATIVE_ENGINE_LIBRARY").ok_or("native runtime")?);
    options.capture_console = true;
    options.fonts = Arc::new(support::document_fonts(html)?);
    options.resource_loader = Arc::new(Document(html.as_bytes().to_owned()));
    drop(config);
    let open = || -> Result<Engine, webscene::Error> {
        let mut engine = Engine::new(options.clone())?;
        engine.resize(width as f64, height as f64, 1.)?;
        support::load_document(&mut engine)?;
        Ok(engine)
    };
    let mut engine = open()?;
    let mut target = support::surface((width, height)).ok_or("surface")?;
    let mut out = io::stdout().lock();
    let mut loaded = false;
    let mut deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let changed = engine.update()?;
        if !loaded && Instant::now() > deadline {
            return Err("fixture did not signal ready".into());
        }
        if changed && engine.scene().is_some_and(|s| s.is_ready()) {
            target.canvas().clear(Color::WHITE);
            engine.draw(target.canvas());
            send(
                &mut out,
                0,
                target
                    .peek_pixels()
                    .ok_or("pixels")?
                    .bytes()
                    .ok_or("bytes")?,
            )?;
            if !loaded {
                // A reset can replace the worker before its first probe
                // completes. Only the first ready paint of a fresh engine
                // proves startup progress. Animation cannot mask a stall.
                let _ = progress.try_send(());
                loaded = true;
            }
        }
        while let Some(d) = engine.take_diagnostic() {
            if d.len() <= 65536 {
                send(&mut out, 1 << 31, d.as_bytes())?
            }
        }
        if !loaded {
            thread::sleep(Duration::from_millis(8));
            continue;
        }
        if Instant::now() >= next_probe {
            if engine.poll_worker_probe()? {
                let _ = progress.try_send(());
                next_probe = Instant::now() + Duration::from_secs(2);
            } else {
                next_probe = Instant::now() + Duration::from_millis(100);
            }
        }
        match rx.recv_timeout(Duration::from_millis(16)) {
            Ok(command) => {
                if command["reset"] == true {
                    // Normal navigation retains the current engine until its
                    // replacement succeeds. Reset discards it unconditionally.
                    // Release the V8 code range before reserving another.
                    drop(engine);
                    engine = open()?;
                    loaded = false;
                    next_probe = Instant::now();
                    deadline = Instant::now() + Duration::from_secs(10);
                } else if let Some(script) = command["script"].as_str() {
                    engine.execute_script(script)?;
                } else if let Some(text) = command["text"].as_str() {
                    engine.text(text)?;
                } else if let Some(key) = command["key"].as_array() {
                    if let [down, code, modifiers] = &key[..] {
                        engine.key(
                            down.as_bool().ok_or("down")?,
                            code.as_u64().ok_or("code")? as u32,
                            modifiers.as_u64().ok_or("modifiers")? as u32,
                        )?;
                    }
                } else if let Some(p) = command["pointer"].as_array() {
                    if let [kind, flags, x, y, dx, dy] = &p[..] {
                        engine.pointer(
                            kind.as_u64().ok_or("kind")? as u32,
                            flags.as_u64().ok_or("flags")? as u32,
                            x.as_f64().ok_or("x")?,
                            y.as_f64().ok_or("y")?,
                            dx.as_f64().ok_or("dx")?,
                            dy.as_f64().ok_or("dy")?,
                        )?;
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
    Ok(())
}

#[test]
#[ignore = "set WEBSCENE_NATIVE_ENGINE_LIBRARY and run with --include-ignored"]
fn standalone_html_is_ready_after_load_but_components_can_wait() {
    fn open(html: &str) -> Engine {
        let mut options =
            RuntimeOptions::new(env::var_os("WEBSCENE_NATIVE_ENGINE_LIBRARY").unwrap());
        options.resource_loader = Arc::new(Document(html.as_bytes().to_owned()));
        let mut engine = Engine::new(options).unwrap();
        engine.resize(120., 80., 1.).unwrap();
        support::load_document(&mut engine).unwrap();
        engine
    }
    fn wait(engine: &mut Engine, ready: bool) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            engine.update().unwrap();
            if engine.scene().is_some_and(|s| s.is_ready() == ready) {
                return;
            }
            assert!(Instant::now() < deadline, "expected ready={ready}");
            thread::sleep(Duration::from_millis(8));
        }
    }

    let mut document = open("<!doctype html><html><body><h1>Orders</h1></body></html>");
    wait(&mut document, true);
    support::load_document(&mut document).unwrap();
    wait(&mut document, true);
    drop(document);

    let mut component = open(
        "<html><body>Waiting<script>window.__webSceneComponentReady=false</script></body></html>",
    );
    wait(&mut component, false);
    // Let the host's default action run and publish another scene. Readiness
    // must remain false until the component explicitly releases it.
    let before = component.scene().unwrap().revision();
    component.resize(130., 80., 1.).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while component.scene().is_none_or(|s| s.revision() <= before) {
        component.update().unwrap();
        assert!(Instant::now() < deadline);
        thread::sleep(Duration::from_millis(8));
    }
    assert!(!component.scene().unwrap().is_ready());
    component
        .execute_script("window.__webSceneComponentReady=true")
        .unwrap();
    wait(&mut component, true);
}

#[test]
fn watchdog_distinguishes_stalls_from_normal_shutdown() {
    let (progress, heartbeats) = mpsc::sync_channel(1);
    progress.send(()).unwrap();
    drop(progress);
    assert!(!supervise(heartbeats, Duration::ZERO));
    let (_live, stalled) = mpsc::sync_channel(1);
    assert!(supervise(stalled, Duration::ZERO));
}

#[test]
#[ignore = "set WEBSCENE_NATIVE_ENGINE_LIBRARY and run with --include-ignored"]
fn idle_worker_answers_probes_across_reload_without_console_or_pixels() {
    let mut options = RuntimeOptions::new(env::var_os("WEBSCENE_NATIVE_ENGINE_LIBRARY").unwrap());
    options.capture_console = false;
    options.resource_loader = Arc::new(Document(b"<html><body>Static</body></html>".to_vec()));
    let mut engine = Engine::new(options).unwrap();
    engine.resize(120., 80., 1.).unwrap();
    for _ in 0..2 {
        support::load_document(&mut engine).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while !engine.scene().is_some_and(|s| s.is_ready()) {
            engine.update().unwrap();
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(8));
        }
        let revision = engine.scene().unwrap().revision();
        for _ in 0..10 {
            assert!(!engine.poll_worker_probe().unwrap());
            while !engine.poll_worker_probe().unwrap() {
                assert!(Instant::now() < deadline);
                thread::sleep(Duration::from_millis(8));
            }
            engine.update().unwrap();
        }
        assert_eq!(engine.scene().unwrap().revision(), revision);
        // A pending operation belongs to this realm, including on teardown.
        assert!(!engine.poll_worker_probe().unwrap());
    }
}

#[test]
fn messages_are_bounded_before_parsing_or_queueing() {
    let mut input = &b"{}\n{\"reset\":true}"[..];
    assert_eq!(
        next_message(&mut input, 3).unwrap(),
        Some(serde_json::json!({}))
    );
    assert_eq!(
        next_message(&mut input, MAX_INPUT).unwrap(),
        Some(serde_json::json!({"reset":true}))
    );
    assert!(next_message(&mut input, MAX_INPUT).unwrap().is_none());

    let long = vec![b' '; MAX_INPUT * 2];
    let mut input = long.as_slice();
    let err = next_message(&mut input, MAX_INPUT).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    assert_eq!(input.len(), MAX_INPUT - 1);

    let escaped = format!(
        r#"{{"html":"{}","width":1,"height":1}}"#,
        r"\u0061".repeat(MAX_HTML)
    );
    let value = next_message(&mut escaped.as_bytes(), MAX_OPEN)
        .unwrap()
        .unwrap();
    assert_eq!(value["html"].as_str().unwrap().len(), MAX_HTML);
}
