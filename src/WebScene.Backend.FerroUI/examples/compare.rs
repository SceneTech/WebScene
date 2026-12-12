//! Render a reviewed local fixture only. This engine is not an untrusted code sandbox.
use std::{
    env, fs,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use webscene::{Engine, RuntimeOptions};

mod support;
use support::Document;

fn capture(engine: &mut Engine, folder: &std::path::Path, state: &str, size: (i32, i32)) {
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut measured = false;
    let mut ready = None;
    loop {
        engine.update().unwrap();
        if engine.scene().is_some_and(|s| s.is_ready()) && !measured {
            engine.execute_script(r#"var boxes = {}; document.querySelectorAll('[data-genome-region]').forEach(function(e) {
                var r=e.getBoundingClientRect();boxes[e.getAttribute('data-genome-region')]=[r.x,r.y,r.width,r.height];
            });console.log('MEASURE_'+JSON.stringify({regions:boxes,state:document.body.getAttribute('data-view') || document.body.getAttribute('data-period')}));"#).unwrap();
            measured = true;
        }
        while let Some(d) = engine.take_diagnostic() {
            if d.contains("MEASURE_") {
                println!("{state} {d}");
                ready = Some(Instant::now());
            } else {
                eprintln!("{d}");
            }
        }
        if ready.is_some_and(|at| at.elapsed() > Duration::from_millis(100)) {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "timed out measuring {state}, measured={measured} scene={:?}",
            engine.scene().map(|s| (s.is_ready(), s.revision()))
        );
        thread::sleep(Duration::from_millis(10));
    }
    let mut surface = support::surface(size).unwrap();
    surface.canvas().clear(skia_safe::Color::WHITE);
    engine.draw(surface.canvas());
    let png = surface
        .image_snapshot()
        .encode(None, skia_safe::EncodedImageFormat::PNG, None)
        .unwrap();
    fs::write(folder.join(format!("webscene-{state}.png")), png.as_bytes()).unwrap();
}

fn main() {
    let mut args = env::args_os().skip(1);
    let source = fs::read(args.next().expect("trusted HTML fixture")).unwrap();
    let folder = PathBuf::from(args.next().expect("output directory"));
    let mut number = |fallback: i32| {
        args.next()
            .map(|v| v.to_str().unwrap().parse::<i32>().unwrap())
            .unwrap_or(fallback)
    };
    let click = (number(946) as f64, number(190) as f64);
    let size = (number(1080), number(720));
    assert!((1..=4096).contains(&size.0) && (1..=4096).contains(&size.1));
    fs::create_dir_all(&folder).unwrap();
    let mut opts =
        RuntimeOptions::new(env::var_os("WEBSCENE_NATIVE_ENGINE_LIBRARY").expect("runtime"));
    opts.capture_console = true;
    opts.fonts = Arc::new(support::document_fonts(std::str::from_utf8(&source).unwrap()).unwrap());
    opts.resource_loader = Arc::new(Document(source));
    let mut engine = Engine::new(opts).unwrap();
    engine.resize(size.0 as f64, size.1 as f64, 1.).unwrap();
    support::load_document(&mut engine).unwrap();
    capture(&mut engine, &folder, "week", size);
    let before = engine.scene().unwrap().revision();
    engine.pointer(2, 1, click.0, click.1, 0., 0.).unwrap();
    engine.pointer(3, 0, click.0, click.1, 0., 0.).unwrap();
    engine.pointer(1, 0, 0., 0., 0., 0.).unwrap();
    // Input is queued on a different worker from script evaluation.
    // Wait for the post-click scene before querying the DOM.
    let deadline = Instant::now() + Duration::from_secs(3);
    while engine.scene().unwrap().revision() == before && Instant::now() < deadline {
        engine.update().unwrap();
        thread::sleep(Duration::from_millis(10));
    }
    capture(&mut engine, &folder, "month", size);
}
