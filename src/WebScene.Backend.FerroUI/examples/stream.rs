//! Low-latency, trusted-document reference host. Never expose this to remote callers.
//! NDJSON in. Little-endian u32 length + RGBA pixels out, high bit for a console record.
use serde_json::Value;
use skia_safe::Color;
use std::{
    env,
    io::{self, BufRead, Write},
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (tx, rx) = mpsc::sync_channel(64);
    thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            let Ok(command) = serde_json::from_str::<Value>(&line) else {
                break;
            };
            if tx.send(command).is_err() {
                break;
            }
        }
    });
    let config = rx.recv()?;
    let width = i32::try_from(config["width"].as_i64().ok_or("width")?)?;
    let height = i32::try_from(config["height"].as_i64().ok_or("height")?)?;
    let html = config["html"].as_str().ok_or("html")?;
    if !(1..=4096).contains(&width) || !(1..=4096).contains(&height) || html.len() > 1048576 {
        return Err("invalid document".into());
    }
    let mut options =
        RuntimeOptions::new(env::var_os("WEBSCENE_NATIVE_ENGINE_LIBRARY").ok_or("native runtime")?);
    options.capture_console = true;
    options.fonts = Arc::new(support::document_fonts(html)?);
    options.resource_loader = Arc::new(Document(html.as_bytes().to_owned()));
    let mut engine = Engine::new(options)?;
    engine.resize(width as f64, height as f64, 1.)?;
    support::load_document(&mut engine)?;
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
            loaded = true;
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
        match rx.recv_timeout(Duration::from_millis(16)) {
            Ok(command) => {
                if command["reset"] == true {
                    support::load_document(&mut engine)?;
                    loaded = false;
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
