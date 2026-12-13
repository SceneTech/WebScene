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

// Candidate-only regression check. Load once and resize without any media
// query transition, so a fresh parse cannot conceal stale computed styles.
fn check_viewport_fonts() {
    let html = br#"<style>
        :root{--fluid:clamp(28px,3vw,40px)}
        h1,h2,h3,h4{line-height:1;margin:0}
        h1{font-size:clamp(28px,3vw,40px)}
        h2{font-size:var(--fluid)}
        </style>
        <h1>Literal</h1><h2>Variable</h2>
        <h3 style="font-size:clamp(28px,3vw,40px)">Inline</h3>
        <h4 style="font-size:var(--fluid)">Inline variable</h4>
        <script>window.__webSceneComponentReady=true;</script>"#;
    check_font_document(html);
    // Without a stylesheet there is no media or rule index to trigger a
    // recascade. Exercise both CSSOM mutation entry points on this path.
    check_font_document(
        br#"
        <h1 style="line-height:1;font-size:clamp(28px,3vw,40px)">Inline</h1>
        <h2 style="line-height:1">Named property</h2>
        <h3 style="line-height:1">Property setter</h3>
        <h4 style="line-height:1;font-size:clamp(28px,3vw,40px)!important">Important</h4>
        <script>
        document.querySelector('h2').style.fontSize='clamp(28px,3vw,40px)';
        document.querySelector('h3').style.setProperty('font-size','clamp(28px,3vw,40px)');
        window.__webSceneComponentReady=true;
        </script>"#,
    );
    // Variable-only CSSOM writes must participate even when the stylesheet
    // has no viewport declaration for a font property.
    check_font_document(
        br#"<style>:root{--base:clamp(28px,3vw,40px);--fluid:var(--base)}
        h1,h2,h3,h4{line-height:1;margin:0}</style>
        <h1>Named property</h1><h2>Setter</h2><h3>Priority</h3><h4>Fallback</h4>
        <script>
        document.querySelector('h1').style.fontSize='var(--fluid)';
        document.querySelector('h2').style.setProperty('font-size','var(--fluid)');
        document.querySelector('h3').style.setProperty('font-size','var(--fluid)','important');
        document.querySelector('h4').style.fontSize='var(--missing,var(--base))';
        window.__webSceneComponentReady=true;
        </script>"#,
    );
}

fn check_font_document(html: &[u8]) {
    let mut opts = RuntimeOptions::new(env::var_os("WEBSCENE_NATIVE_ENGINE_LIBRARY").unwrap());
    opts.capture_console = true;
    opts.resource_loader = Arc::new(Document(html.to_vec()));
    let mut engine = Engine::new(opts).unwrap();
    let mut revision = 0;
    for (width, expected) in [(1080, 32.4), (390, 28.), (1800, 40.), (1080, 32.4)] {
        engine.resize(width as f64, 720., 1.).unwrap();
        if revision == 0 {
            support::load_document(&mut engine).unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut measured = false;
        'poll: loop {
            assert!(Instant::now() < deadline, "timed out at {width}px");
            engine.update().unwrap();
            if let Some(scene) = engine.scene().filter(|scene| {
                !measured
                    && scene.is_ready()
                    && scene.revision() > revision
                    && scene.viewport() == (width as f32, 720.)
            }) {
                revision = scene.revision();
                engine.execute_script(
                    "console.log('HEADING_'+['h1','h2','h3','h4'].map(t=>document.querySelector(t).getBoundingClientRect().height).join(','))"
                ).unwrap();
                measured = true;
            }
            while let Some(d) = engine.take_diagnostic() {
                let record: serde_json::Value = serde_json::from_str(&d).unwrap();
                if let Some(height) = record["message"]
                    .as_str()
                    .and_then(|v| v.strip_prefix("HEADING_"))
                {
                    let heights: Vec<_> = height
                        .split(',')
                        .map(|v| v.parse::<f64>().unwrap())
                        .collect();
                    println!("{width}px headings {heights:?}, expected {expected}");
                    assert_eq!(heights.len(), 4);
                    assert!(heights.iter().all(|v| (v - expected).abs() < 0.1));
                    break 'poll;
                }
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
}

fn main() {
    let mut args = env::args_os().skip(1);
    let source = args.next().expect("trusted HTML fixture");
    if source == "--check-viewport-fonts" {
        return check_viewport_fonts();
    }
    let source = fs::read(source).unwrap();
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
