//! Render a reviewed local fixture only. This engine is not an untrusted code sandbox.
use std::{
    env, fs,
    path::PathBuf,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use webscene::{Engine, ResourceLoader, ResourceRequest, ResourceResponse, RuntimeOptions};

struct Document(Vec<u8>);
const URL: &str = "https://fixture.invalid/index.html";
impl ResourceLoader for Document {
    fn load(&self, request: &ResourceRequest) -> Result<ResourceResponse, String> {
        if request.url == URL && request.method == "GET" {
            Ok(ResourceResponse {
                content: self.0.clone(),
            })
        } else {
            Err("only the in-memory fixture is available".into())
        }
    }
}

fn capture(engine: &mut Engine, folder: &std::path::Path, state: &str) {
    let deadline = Instant::now() + Duration::from_secs(8);
    let mut measured = false;
    let mut ready = None;
    loop {
        engine.update().unwrap();
        if engine.scene().is_some_and(|s| s.is_ready()) && !measured {
            engine.execute_script(r#"var boxes = {}; document.querySelectorAll('[data-genome-region]').forEach(function(e) {
                var r=e.getBoundingClientRect();boxes[e.getAttribute('data-genome-region')]=[r.x,r.y,r.width,r.height];
            });console.log('MEASURE_'+JSON.stringify({regions:boxes,state:document.body.getAttribute('data-period')}));"#).unwrap();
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
    let mut surface = skia_safe::surfaces::raster_n32_premul((1080, 720)).unwrap();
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
    fs::create_dir_all(&folder).unwrap();
    let mut opts =
        RuntimeOptions::new(env::var_os("WEBSCENE_NATIVE_ENGINE_LIBRARY").expect("runtime"));
    opts.capture_console = true;
    opts.resource_loader = Arc::new(Document(source));
    let mut engine = Engine::new(opts).unwrap();
    engine.resize(1080., 720., 1.).unwrap();
    engine.load_url(URL).unwrap();
    capture(&mut engine, &folder, "week");
    engine.pointer(2, 1, 946., 190., 0., 0.).unwrap();
    engine.pointer(3, 0, 946., 190., 0., 0.).unwrap();
    engine.pointer(1, 0, 0., 0., 0., 0.).unwrap();
    capture(&mut engine, &folder, "month");
}
