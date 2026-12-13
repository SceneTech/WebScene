use std::env;

// Only the disposable stream example consumes this label. Ordinary builds
// without a source revision remain usable outside release packaging.
fn frame_identity() -> Option<String> {
    if env::var("PROFILE").ok()?.as_str() != "release" {
        return None;
    }
    println!("cargo:rerun-if-env-changed=WEBSCENE_FRAME_REVISION");
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    let revision = env::var("WEBSCENE_FRAME_REVISION")
        .or_else(|_| env::var("GITHUB_SHA"))
        .ok()?;
    if revision.len() != 40 || !revision.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let system = match env::var("CARGO_CFG_TARGET_OS").ok()?.as_str() {
        "macos" => "osx",
        "windows" => "win",
        "linux" => "linux",
        _ => return None,
    };
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").ok()?.as_str() {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        _ => return None,
    };
    Some(format!("{system}-{arch}/{}", revision.to_ascii_lowercase()))
}

fn main() {
    let identity = frame_identity().unwrap_or_else(|| "unversioned".into());
    println!("cargo:rustc-env=WEBSCENE_FRAME_IDENTITY={identity}");
    println!("cargo:rerun-if-changed=include/webscene_native_engine.h");
    bindgen::Builder::default()
        .header("include/webscene_native_engine.h")
        .clang_args(["-x", "c++", "-std=c++17"])
        .allowlist_function("webscene_engine_(get_abi_version|prewarm|create_with_options|destroy|load_url|execute_script|enqueue|enqueue_resize_frame|acquire_next_scene|request_scene_checkpoint|requires_animation_frame|set_visible|get_cursor|set_preferred_color_scheme|request_low_memory|copy_last_error|configure_diagnostics|take_diagnostic|copy_runtime_failure|take_host_request)")
        .allowlist_function("webscene_engine_(begin_evaluate_v3|take_invoke_result_v3)")
        .allowlist_function("webscene_interop_result_release_v3")
        .allowlist_function("webscene_scene_(release|acknowledge)")
        .allowlist_type("webscene_(scene_view|engine_options|input_event|text_metrics)")
        .allowlist_type("webscene_text_metrics_with_font")
        .allowlist_var("WEBSCENE_(INPUT_.*|DIAGNOSTIC_.*)")
        .dynamic_library_name("NativeApi")
        .dynamic_link_require_all(true)
        .derive_default(true)
        .generate()
        .expect("generate bindings to WebScene ABI 3")
        .write_to_file(std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("bindings.rs"))
        .unwrap();
}
