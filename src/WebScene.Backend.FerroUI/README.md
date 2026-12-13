# WebScene for FerroUI

`webscene` hosts WebScene documents in a native Rust/FerroUI control. It
loads the WebScene native engine directly; no .NET runtime or WebView is required.
This is an initial desktop presenter, ported from the Avalonia backend on the
**WebScene 1.0.37 NuGet release commit
`6f58dcf018d7380f80320f48b7c48c8486e99351`**. The presenter uses the published
[FerroUI 0.5.0 crates](https://crates.io/crates/ferroui/0.5.0).

![WebScene HTML and Canvas2D inside a FerroUI control](examples/showcase.png)

## Run the example

Install Rust, a C/C++ toolchain, libclang, Python 3, and Ninja. Skia may build from
source when its release does not contain a binary for the selected features. On
Linux, FerroUI also requires the platform development libraries described in its
[build documentation](https://github.com/wieslawsoltes/FerroUI).

From this directory:

```sh
# Downloads NuGet 1.0.37 for this machine and checks all four payload hashes
# against the package's native runtime manifest. Prints the native library path.
python3 tool/fetch_runtime.py

cargo run --locked --example showcase -- /absolute/path/to/libwebscene_native_engine.dylib
```

Use `webscene_native_engine.dll` on Windows or `libwebscene_native_engine.so` on
Linux. Keep `icudtl.dat`, `webscene_bootstrap_snapshot.bin` and
`webscene_bootstrap_snapshot.meta` beside the library. The helper puts these in
`target/runtime/1.0.37/<rid>/`. An optional second argument selects another absolute
document URL, including a `file:` URL. The default example exercises DOM text,
rounded boxes, a clickable button, text input, and a Canvas2D chart.

`WEBSCENE_SMOKE_EXIT_MS=3000` closes the example automatically. On this development
machine, the installed Xcode 27 SDK triggers a rust-skia 0.153.3 bindgen error
(`std___hash_table___node_allocator`). Selecting the installed macOS 26.5 SDK with
`SDKROOT` avoids that upstream issue; this is not needed on unaffected SDKs.

## Embed the control

The Cargo package and Rust import are both named `webscene`. Add a path dependency
to your FerroUI 0.5.0 application. Use `=0.5.0` for any direct FerroUI dependencies
so that your application and WebScene share the same control types.

```toml
[dependencies]
webscene = { path = "../WebScene/src/WebScene.Backend.FerroUI" }
```

After setting up FerroUI with its Skia renderer:

```rust,no_run
use webscene::{RuntimeOptions, WebSceneView};

let view = WebSceneView::new();
view.on_error(|error| eprintln!("WebScene: {error}"));
view.on_diagnostic(|json| eprintln!("{json}"));
view.on_host_request(|json| {
    // Application-owned capabilities: clipboard, downloads, external links, etc.
    eprintln!("Host request: {json}");
});
view.open(RuntimeOptions::new("/absolute/path/to/native/library"))?;
view.load_url("https://example.test/application.html")?;
// Place `view` in the FerroUI visual tree, e.g. as Window.Content.
view.execute_script("document.body.style.background = '#182338'")?;
# Ok::<(), webscene::Error>(())
```

`RuntimeOptions` accepts an optional compilation cache directory, console capture,
and an `Arc<dyn ResourceLoader>`. The default loader handles file and HTTP(S)
resources, including GET/POST request bodies. Custom loaders can supply packaged
assets and enforce application-specific origin/access policy. Loader callbacks
run on the native worker: they must not access FerroUI objects or call the engine.
The two-call resource copy protocol fetches a response once, including POSTs.
PNG/JPEG image bytes are carried through the same SVG envelope as Avalonia.

`on_diagnostic` receives native JSON diagnostics for exceptions and resource
failures; console messages are opt-in. `on_error` reports terminal runtime or
presenter failures, also available through `last_error()`. Host requests are
forwarded as JSON to the application. Callbacks run on the UI thread after the
engine borrow is released, so they can execute scripts or close the control.

Each navigation creates a fresh engine, retaining viewport, scale, visibility and
color scheme. `execute_script` queues work asynchronously; applications that need
to sequence native input after a script should wait for an application-level
acknowledgement.

`close()` stops the timer and synchronously destroys the engine. By default, detaching
pauses the engine and reattaching resumes the same document. For transient
previews call `view.set_close_when_hidden(true)`. Detaching then closes the
engine immediately. Effective invisibility closes it on the next timer tick.
After either event, `is_open()` is false. Use `open` and `load_url` to play again.
If panning clips the entire control without changing its visibility, the
canvas owner must call `close()` when the intersection becomes empty. Dropping a view also stops
its timer. The loaded native module stays resident because V8 owns process-wide
state. A process can use multiple engines from one native library, but cannot
switch between runtime builds.

## Implementation and scope

- ABI bindings are generated from the included release header. Engine ABI **3**
  deliberately retains scene-view ABI **2**. A test detects divergence from the
  repository's native header.
- Immutable native scenes are copied under their leases, validated, compiled and
  acknowledged in order. A missing base revision requests a checkpoint. Candidate
  state is committed only after all its layers compile successfully.
- DOM backgrounds and foregrounds surround retained Canvas2D layers, matching the
  Avalonia presentation model. Canvas layers are isolated so `clearRect` and
  compositing cannot erase the document behind them. Canvas sources are compiled
  before dependent `drawImage` operations, including reversed DOM order.
- Skia custom draw operations own immutable pictures, independent of native
  engine lifetime. DOM text, rectangles, rounded/elliptical corners, side borders,
  clipping, transforms, opacity, shadows, simple linear gradients, SVG, and the
  Canvas2D path/state/text/compositing operations are implemented.
- Text layout callbacks and painting use the same Skia fonts and HarfBuzz glyph
  advances, with Unicode bidi ordering, font fallback, letter and word spacing.
  HarfBuzz is shared with FerroUI; Skia's separate textlayout library is disabled.
  SVG uses resvg and retains a raster at twice its logical size in the Skia picture.
- The focusable control forwards pointer buttons and modifiers, capture and
  capture loss, wheel, keys, Unicode scalar text, surface exit, logical viewport
  size and device scale. It exposes native cursors and color-scheme selection.
- The composited control submits animation frames and consumes published scenes
  on FerroUI's render clock. It invalidates the composition visual when the
  retained frame changes. Layout size changes enqueue a paired resize and
  animation frame immediately. While the worker lays out the new viewport, the
  compositor clips the previous frame at its original scale. A completed resize
  also wakes the compositor during a native window drag. The dispatcher timer
  handles scale, cursor, and diagnostics, and drives presentation when a
  composition visual is unavailable.
  It stops while detached.
- The showcase uses a persistent per-user cache for assets and compiled scripts.
  Set `WEBSCENE_CACHE_DIR` to override its location. The HTTP loader honors
  freshness and revalidates cached assets using ETag or Last-Modified.

This is not feature parity with `WebScene.Sdk.Avalonia`. Packaged Component Profile
validation/lifecycle, typed interop and Inspector/CDP wrappers, web-font
discovery from remote stylesheets, full IME composition, accessibility tree projection, host-service
implementations, and GPU texture import/Canvas checkpoint transfer remain outside
this crate. It requires the **Skia** FerroUI backend. Complex CSS background
repeat/position/size combinations and full SVG/CSS fidelity are not certified.
Unknown draw command kinds produce an error instead of acknowledging a partial
frame. The existing Avalonia and Uno backends are unchanged.

The crate is portable Rust over the desktop native ABI, but **macOS arm64** is the
locally exercised platform. Windows and Linux builds and native integrations need
platform validation before being treated as supported releases. The NuGet native
runtime's own OS and architecture requirements still apply.

## Native runtime

The WebScene NuGet package supplies the native engine binaries. Ship the matching
1.0.37 runtime files with your application and pass their native library path
through `RuntimeOptions`.

### Test a candidate package before publishing

From the repository checkout, use a trusted native package built from this
commit. The local package flag requires an expected version. The loader
checks the target, release configuration, ABI and four payload hashes before
writing files. It separates build outputs by manifest digest so a candidate
cannot replace the pinned release of the same version. The hashes verify
consistency with the manifest, not the identity of the package publisher.

```sh
export WEBSCENE_NATIVE_ENGINE_LIBRARY="$(python3 tool/fetch_runtime.py \
  --package "$NUPKG" --version "$PACKAGE_VERSION")"
cargo test --locked --all-targets -- --include-ignored --test-threads=1
cargo build --locked --example stream
python3 tool/check_stream.py
```

The check drives an actual renderer process through a responsive grid,
a checked filter, a modal confirmation, a changed count and a reset. It
measures the grid bounds and checkbox pixels, compares the reset pixels
and checks clean exit. It writes five PNGs to `target/frame-check`. This
check specifically needs the new native fixes. A 1.0.37 library can pass
the base integration tests and fail this check.

The **NuGet packages** workflow offers `check_frames` for manual branch builds
with publishing disabled. It consumes the native artifacts from that run on
Linux x64, Windows x64 and macOS arm64, then saves the runtime manifests
and playback screenshots. The optional job exercises the standalone presenter
and helper. Desktop application embedding requires separate testing.

## Validation

```sh
cargo fmt --check
cargo test --locked --all-targets
cargo test --locked --doc
cargo package --locked

# Explicitly runs real-engine and FerroUI headless integration tests.
export WEBSCENE_NATIVE_ENGINE_LIBRARY=/absolute/path/to/native/library
cargo test --locked --all-targets -- --include-ignored --test-threads=1
cargo build --locked --example stream
python3 tool/check_lifetime.py

# Optional PNG output from the native renderer and actual FerroUI control tests:
export WEBSCENE_SCREENSHOT=/tmp/webscene-scene.png
export WEBSCENE_CONTROL_SCREENSHOT=/tmp/webscene-control.png
```

The FerroUI presenter workflow runs the native tests and lifetime check on
Linux x64, Windows x64 and macOS arm64 with the pinned release. The lifetime
check starts two real stream processes. One must still accept edits after
17 idle seconds, reset the original pixels and exit cleanly when its input
closes. The other must exit with status 124 when its JavaScript worker stalls.
The optional package workflow repeats this check with freshly built libraries.

The default suite needs no WebScene native library. Integration tests are marked
ignored so CI and consumers must deliberately provide a runtime. They exercise
real V8 document execution, rendering, input dispatch, resize, reload, and control
attach/detach/teardown. The library can also be driven without FerroUI through
`Engine`, for custom presentation or offscreen rendering.

## Compare reviewed HTML fixtures

Use trusted local test data only. The native engine executes JavaScript and
the examples deliberately restrict resource loading to one in-memory document.
Both examples display ordinary HTML after the window load event. A component
that needs more time can set `window.__webSceneComponentReady = false` during
startup and change it to `true` when ready. Each reset applies the same rule.

```sh
export WEBSCENE_NATIVE_ENGINE_LIBRARY="$(python3 tool/fetch_runtime.py)"
cargo build --locked --example compare --example stream
cargo test --locked -- --include-ignored
target/debug/examples/compare /path/to/solstice.html /tmp/captures
target/debug/examples/compare /path/to/relay.html /tmp/relay 979 144 1080 720
```

The optional arguments are the click coordinates followed by viewport width
and height, in CSS pixels. Defaults preserve the Solstice probe. The PNG names
`webscene-week.png` and `webscene-month.png` denote the initial and clicked
states. Console measurements report the actual `data-view` or `data-period`
and the rectangles of tagged regions. The presenter supports stacked linear
gradients, diagonal directions, angle units, implicit stops, pixel stops and
circular gradients with a percentage center when supplied as a scene layer.
Support also depends on which CSS the installed native runtime publishes.

## Private document fonts

Register trusted font bytes with `FontSet::register(family, weight, bytes)` and
assign the set to `RuntimeOptions::fonts` before creating an engine. The same
private faces are available to worker measurements, DOM text and canvas text
without installing them globally. The examples below read top-level
`@font-face` rules from inline styles with base64 `data:font/` sources.
They support normal faces with a single weight. They do not download fonts,
process conditional font rules or update the collection after navigation.
Format support depends on Skia on the target platform. WOFF2 was exercised on Linux x64.

## Drive a local frame from a desktop host

The `stream` example owns the native engine in a child process. This lets a
desktop host consume the rendered frames without linking two versions of
FerroUI and Skia. It is a trusted developer tool with a script command.
Do not expose its input as a service or use it for unreviewed content.

Send one JSON object per line on stdin. The first object contains integer
`width` and `height` and a string `html` (maximum 1 MiB). Subsequent messages
use one of the following formats. The opening JSON line is limited to 6 MiB
plus 4 KiB to allow for escaping. Each subsequent line is limited to 64 KiB.
These wire limits include the line ending. An oversized or malformed message
closes the input queue. At most 64 commands wait in the queue.

```json
{"pointer":[2,1,979,144,0,0]}
{"pointer":[3,0,979,144,0,0]}
{"key":[true,80,0]}
{"key":[false,80,0]}
{"text":"example"}
{"script":"console.log(document.title)"}
{"reset":true}
```

Pointer values follow Engine::pointer (kind, flags, x, y, dx, dy). Keyboard
values are down, key code and modifiers. Closing stdin ends the process.
Each stdout record has a little-endian 32-bit prefix. Bit 31 identifies
a UTF-8 diagnostic. The remaining 31 bits give the byte count. Image records
are packed RGBA8 rows of a frame composited over white. Only changed scenes
publish pixels. Continue draining stdout while sending input.

### Worker lifetime

The stream process checks its JavaScript worker about every two seconds.
A fixed expression runs through ABI 3 and the helper releases each result
before it queues another. The probe works without console output or animation.
An idle document does not need to publish pixels to stay alive. Reset drops
the previous engine and any outstanding probe before starting a replacement.
This avoids reserving two V8 code ranges at once. The first ready paint of
each new engine also counts as progress so rapid resets can continue even
when they interrupt probes. Later paints do not refresh the timeout.

An independent thread terminates the helper with exit code 124 after 15 seconds
without progress, including during blocked startup, output or shutdown.
Drain stdout continuously. The deadline is a last resort for this disposable
process. Hosts should still close the input and reap the child promptly on Stop,
navigation or loss of visibility. The library itself never exits the host.
This check does not impose a memory budget or isolate untrusted scripts.

### Versioned desktop transport bundles

For a candidate build, dispatch **NuGet packages** on the desired revision with
`check_frames` enabled and publishing disabled. Each desktop job verifies the
NuGet manifest and payload, builds the release stream helper, then runs the
interaction and lifetime checks from the extracted bundle. The
`frame-runtime-<rid>-<attempt>` artifact contains a ZIP and a JSON receipt.
Supported jobs build Linux x64, Windows x64, and macOS arm64. These are internal
test artifacts. Review the engine and third-party redistribution requirements
before publishing binaries.

To reproduce the packaging stage with a trusted package from that revision,
run from this directory on the target platform. Use `stream.exe` on Windows.

```sh
WEBSCENE_FRAME_REVISION="$(git rev-parse HEAD)" cargo build --locked --release --example stream
python3 -B tool/frame_bundle.py pack --package "$NUPKG" --version "$PACKAGE_VERSION" \
  --revision "$(git rev-parse HEAD)" --rid linux-x64 --stream target/release/examples/stream \
  --output target/bundles
python3 -B tool/frame_bundle.py unpack "$ARCHIVE" --sha256 "$ARCHIVE_SHA256" --target target/frame-install
export WEBSCENE_NATIVE_ENGINE_LIBRARY="$PWD/target/frame-install/libwebscene_native_engine.so"
python3 tool/check_stream.py --stream target/frame-install/stream
python3 tool/check_lifetime.py --stream target/frame-install/stream
```

The native package must declare the expected package ID, version and Git commit
in its NuGet specification. Build the release helper from the same clean, trusted
checkout. Cargo embeds the target platform and revision supplied by
`WEBSCENE_FRAME_REVISION` or, by default in GitHub Actions, `GITHUB_SHA`.
The packer checks the label without running the binary and rejects missing,
duplicate and mismatched labels. A debug helper or a local build without a
revision can only be used for development. The label catches build mix-ups.
It cannot authenticate the binary or detect uncommitted changes.
The bundle retains the native licenses and notices, including a combined
`native-graphics-NOTICES.txt` checked against the graphics license map when
present. Windows x64 and macOS arm64 bundles preserve the verified adjacent
graphics libraries when supplied. Linux x64 currently uses CPU-only packages.
The Windows loader searches the native library directory for its dependencies
without changing the process-wide DLL search path.

For candidates containing the responsive typography changes, also run
`cargo run --locked --example compare -- --check-viewport-fonts` against
the extracted runtime.

Obtain the archive digest from a trusted build, independently of any downloaded
payload. The receipt also gives the SHA-256 of `frame-runtime.json` for pinning
in a host build. Hashes check integrity. They cannot authenticate the publisher.
The archive uses sorted names, fixed timestamps and file modes. Repacking identical
inputs on the same Python/zlib toolchain produces identical bytes. Rebuilding the
native SDK on a different compiler or OS can produce different inputs.

For local engineering only, replace `--package` with `--development-library`
and use an explicit `-dev.` version. This accepts a no-snapshot engine and its
adjacent ICU data. It sets `development: true` so release hosts can reject it.
Neither form supplies an OS sandbox. A host running user content must isolate
the process, validate the exact bundle and bound its resources.
