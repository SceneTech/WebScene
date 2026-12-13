use crate::{
    ffi::{webscene_canvas_layer as Layer, webscene_scene_command as Command},
    Error, Scene,
};
use skia_safe::{
    BlendMode, Canvas, ClipOp, Color, Image, Matrix, Paint, Path, PathBuilder, PathFillType,
    Picture, PictureRecorder, Point, RRect, Rect, M44,
};
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, OnceLock},
};

#[derive(Default)]
pub(crate) struct Frame {
    background: Option<Picture>,
    foreground: Option<Picture>,
    layers: Vec<RetainedLayer>,
}
impl Frame {
    pub fn draw(&self, canvas: &Canvas) {
        if let Some(p) = &self.background {
            canvas.draw_picture(p, None, None);
        }
        for l in &self.layers {
            let m = &l.meta;
            if m.width <= 0.0 || m.height <= 0.0 || m.bitmap_width == 0 || m.bitmap_height == 0 {
                continue;
            }
            let save = canvas.save();
            canvas.clip_rect(
                Rect::from_xywh(m.x, m.y, m.width, m.height),
                ClipOp::Intersect,
                false,
            );
            canvas.translate((m.x, m.y));
            canvas.scale((
                m.width / m.bitmap_width as f32,
                m.height / m.bitmap_height as f32,
            ));
            canvas.save_layer_alpha_f(
                Rect::from_wh(m.bitmap_width as f32, m.bitmap_height as f32),
                1.0,
            );
            canvas.draw_picture(&l.picture, None, None);
            canvas.restore_to_count(save);
        }
        if let Some(p) = &self.foreground {
            canvas.draw_picture(p, None, None);
        }
    }
}
#[derive(Clone)]
struct RetainedLayer {
    meta: Layer,
    picture: Picture,
}
#[derive(Default)]
pub(crate) struct Renderer {
    pub fonts: Arc<crate::FontSet>,
    revision: u64,
    layers: BTreeMap<u32, RetainedLayer>,
    svg: SvgCache,
    pub frame: Arc<Frame>,
    pub viewport: (f32, f32),
}
impl Renderer {
    pub fn accepts(&self, scene: &Scene) -> bool {
        scene.header.flags & 1 != 0
            || scene.header.base_revision == self.revision
            || scene.header.revision == self.revision
    }
    pub fn apply(&mut self, scene: &Scene) -> Result<(), Error> {
        if scene.header.revision == self.revision && scene.header.flags & 1 == 0 {
            return Ok(());
        }
        let checkpoint = scene.header.flags & 1 != 0;
        // Build the entire candidate first. A failed layer must not partially mutate retained state.
        let mut layers = if checkpoint {
            BTreeMap::new()
        } else {
            self.layers.clone()
        };
        let (background, foreground) = if scene.header.flags & 2 != 0 {
            (
                Some(dom(scene, false, &mut self.svg, &self.fonts)?),
                Some(dom(scene, true, &mut self.svg, &self.fonts)?),
            )
        } else if checkpoint {
            (None, None)
        } else {
            (self.frame.background.clone(), self.frame.foreground.clone())
        };
        for l in &scene.layers {
            if l.flags & 2 != 0 {
                layers.remove(&l.node_id);
            } else if l.flags & 1 == 0 {
                return Err(Error(format!("Unsupported canvas layer flags {}", l.flags)));
            }
        }
        // drawImage(canvas) can refer to a source later in DOM order. Resolve changed
        // source layers first. Cycles and self-copies see the previous retained version.
        let mut states = vec![0u8; scene.layers.len()];
        for i in 0..scene.layers.len() {
            compile_layer(
                i,
                scene,
                &mut layers,
                &mut states,
                &mut self.svg,
                &self.fonts,
            )?;
        }
        let mut ordered: Vec<_> = layers.values().cloned().collect();
        ordered.sort_by_key(|l| (l.meta.reserved as i32, l.meta.node_id));
        self.frame = Arc::new(Frame {
            background,
            foreground,
            layers: ordered,
        });
        self.layers = layers;
        self.revision = scene.header.revision;
        self.viewport = (scene.header.viewport_width, scene.header.viewport_height);
        Ok(())
    }
}
pub(crate) fn rgba(n: u32) -> Color {
    Color::from_argb(n as u8, (n >> 24) as u8, (n >> 16) as u8, (n >> 8) as u8)
}
fn paint(c: Color) -> Paint {
    let mut p = Paint::default();
    p.set_color(c).set_anti_alias(true);
    p
}
fn rect(c: &Command) -> Rect {
    Rect::from_xywh(c.x, c.y, c.width, c.height)
}
fn unsupported(what: &str, kind: u32) -> Error {
    Error(format!(
        "FerroUI presenter does not support {what} command {kind}"
    ))
}
// Match the native DOM clip resource flags, independent of canvas path flags.
fn clip_shape(canvas: &Canvas, scene: &Scene, c: &Command, rounded: RRect) {
    if c.flags & (1 << 31) == 0 {
        canvas.clip_rrect(rounded, ClipOp::Intersect, true);
        return;
    }
    let empty = || {
        canvas.clip_rect(Rect::default(), ClipOp::Intersect, false);
    };
    let Some(mut path) = Path::from_svg(scene.string(c.flags & 0x0fff_ffff)) else {
        return empty();
    };
    if c.flags & (1 << 30) != 0 {
        path.set_fill_type(PathFillType::EvenOdd);
    }
    let relative = c.flags & (1 << 29) != 0;
    let unit_box = c.flags & (1 << 28) != 0;
    if unit_box && !(c.width > 0. && c.height > 0.) {
        return empty();
    }
    if unit_box || relative {
        let (sx, sy) = if unit_box {
            (c.width, c.height)
        } else {
            (1., 1.)
        };
        let (x, y) = if relative { (c.x, c.y) } else { (0., 0.) };
        path = path.with_transform(&matrix(&[sx, 0., 0., sy, x, y]));
    }
    canvas.clip_path(&path, ClipOp::Intersect, true);
}

fn backdrop_filter(resource: &str) -> Option<skia_safe::ImageFilter> {
    use skia_safe::{color_filters, image_filters, ColorMatrix, TileMode};
    let mut filter = None;
    for (i, part) in resource
        .strip_prefix("webscene-backdrop-v1\t")?
        .split(';')
        .enumerate()
    {
        let (kind, amount) = part.split_once('=')?;
        let amount: f32 = amount.parse().ok()?;
        if i >= 16 || !amount.is_finite() || amount < 0. {
            return None;
        }
        filter = Some(match kind {
            "blur" if amount <= 64. => {
                image_filters::blur((amount, amount), TileMode::Clamp, filter, None)?
            }
            "saturate" if amount <= 10. => {
                let mut m = ColorMatrix::default();
                m.set_saturation(amount);
                image_filters::color_filter(color_filters::matrix(&m, None), filter, None)?
            }
            _ => return None,
        });
    }
    filter
}

fn dom(
    scene: &Scene,
    foreground: bool,
    svg: &mut SvgCache,
    fonts: &crate::FontSet,
) -> Result<Picture, Error> {
    let mut recorder = PictureRecorder::new();
    let canvas = recorder.begin_recording(
        Rect::from_wh(
            scene.header.viewport_width.max(1.0),
            scene.header.viewport_height.max(1.0),
        ),
        false,
    );
    let root = canvas.save();
    for (index, c) in scene.commands.iter().enumerate() {
        let rounded = rounded_at(scene, index);
        let mut p = paint(rgba(c.rgba));
        match c.kind {
            30 => {
                canvas.save_layer_alpha(None, c.rgba & 255);
            }
            31 | 13 | 16 | 20 => {
                if canvas.save_count() > root + 1 {
                    canvas.restore();
                }
            }
            12 => {
                canvas.save();
                clip_shape(canvas, scene, c, rounded);
            }
            48 => {
                if foreground
                    && c.x.is_finite()
                    && c.y.is_finite()
                    && c.width > 0.
                    && c.height > 0.
                    && c.width * c.height <= 67_108_864.
                {
                    if let Some(filter) = backdrop_filter(scene.string(c.flags)) {
                        let count = canvas.save();
                        canvas.clip_rrect(rounded, ClipOp::Intersect, true);
                        let bounds = rect(c);
                        canvas.save_layer(
                            &skia_safe::canvas::SaveLayerRec::default()
                                .bounds(&bounds)
                                .backdrop(&filter),
                        );
                        canvas.restore_to_count(count);
                    }
                }
            }
            15 => {
                canvas.save();
                canvas.translate((c.x, c.y));
                canvas.scale((c.width, c.height));
                canvas.translate((-c.x, -c.y));
            }
            19 => {
                canvas.save();
                canvas.rotate(c.stroke_width, Some((c.x, c.y).into()));
            }
            1 | 9 if (c.kind == 9) == foreground => {
                canvas.draw_rect(rect(c), &p);
            }
            2 | 14 if (c.kind == 14) == foreground => {
                p.set_stroke_width((c.flags as f32 / 100.0).max(0.1));
                canvas.draw_line((c.x, c.y), (c.width, c.height), &p);
            }
            7 | 10 if (c.kind == 10) == foreground => {
                canvas.draw_rrect(rounded, &p);
            }
            8 | 11 if (c.kind == 11) == foreground => {
                p.set_style(skia_safe::paint::Style::Stroke)
                    .set_stroke_width(if c.stroke_width > 0.0 {
                        c.stroke_width
                    } else {
                        (c.flags & 0xffff) as f32 / 100.0
                    });
                draw_rounded_border(canvas, &rounded, c.flags, &p);
            }
            17 | 18 if (c.kind == 18) == foreground => {
                if c.stroke_width > 0.0 {
                    p.set_mask_filter(skia_safe::MaskFilter::blur(
                        skia_safe::BlurStyle::Normal,
                        c.stroke_width * 0.5,
                        None,
                    ));
                }
                canvas.draw_rrect(rounded, &p);
            }
            3 if foreground => {
                let parts: Vec<_> = scene.string(c.flags).splitn(7, '\t').collect();
                if parts.len() < 6 {
                    continue;
                }
                let size = parts[0].parse().unwrap_or(16.0);
                let text = parts[if parts.len() == 7 { 6 } else { 5 }];
                let para = crate::text::paragraph(
                    fonts,
                    text,
                    parts[4],
                    size,
                    parts[2].parse().unwrap_or(400),
                    c.radius_top_left,
                    c.radius_top_right,
                );
                let width = para.max_intrinsic_width();
                let x = c.x
                    + match parts[3] {
                        "center" => (c.width - width) * 0.5,
                        "right" | "end" => c.width - width,
                        _ => 0.0,
                    };
                para.paint(
                    canvas,
                    (x, c.y + ((c.height - para.height()) * 0.5).max(0.0)),
                    &p,
                );
            }
            4 | 5 if foreground => {
                let parts: Vec<_> = scene.string(c.flags).splitn(4, '\t').collect();
                if parts.len() != 4 {
                    continue;
                }
                let vb = numbers(parts[0]);
                if vb.len() < 4 || vb[2] <= 0.0 || vb[3] <= 0.0 {
                    continue;
                }
                if let Some(path) = Path::from_svg(parts[3]) {
                    let save = canvas.save();
                    canvas.rotate(
                        c.stroke_width,
                        Some((c.x + c.width * 0.5, c.y + c.height * 0.5).into()),
                    );
                    canvas.translate((c.x, c.y));
                    canvas.scale((c.width / vb[2], c.height / vb[3]));
                    canvas.translate((-vb[0], -vb[1]));
                    let transform = numbers(parts[2]);
                    if transform.len() == 6 {
                        canvas.concat(&matrix(&transform));
                    }
                    if c.kind == 5 {
                        p.set_style(skia_safe::paint::Style::Stroke)
                            .set_stroke_width(parts[1].parse().unwrap_or(1.0));
                    }
                    canvas.draw_path(&path, &p);
                    canvas.restore_to_count(save);
                }
            }
            6 if foreground => {
                if let Some(crate::scene::Resource::Raster(image)) =
                    scene.strings.get(c.flags as usize)
                {
                    // The native layout engine supplies the object-fit destination
                    // and the rounded content box clip preceding this command.
                    canvas.draw_image_rect_with_sampling_options(
                        image,
                        None,
                        rect(c),
                        skia_safe::FilterMode::Linear,
                        &Paint::default(),
                    );
                } else {
                    svg.draw(canvas, scene.string(c.flags), rect(c), c.stroke_width)?;
                }
            }
            21 | 22 if (c.kind == 22) == foreground => {
                let resource = scene.string(c.flags);
                let gradient = resource
                    .strip_prefix("webscene-bg-v2\t")
                    .and_then(|s| s.split('\t').next())
                    .unwrap_or(resource);
                // CSS paints the first image closest to the viewer. An image's
                // opacity comes from its stops, not its fallback background color.
                for layer in split_components(gradient).into_iter().rev() {
                    if layer == "none" {
                        continue;
                    }
                    let shader = linear_gradient(layer, rect(c))
                        .or_else(|| radial_gradient(layer, rect(c)))
                        .or_else(|| conic_gradient(layer, rect(c)))
                        .ok_or_else(|| {
                            Error(format!("Unsupported background gradient: {layer}"))
                        })?;
                    p.set_alpha(255).set_shader(shader);
                    canvas.draw_rrect(rounded, &p);
                }
            }
            33 | 34 if (c.kind == 34) == foreground => {
                border_polygon(canvas, c, &p);
            }
            1..=22 | 32..=34 => {}
            _ => return Err(unsupported("DOM", c.kind)),
        }
    }
    canvas.restore_to_count(root);
    recorder
        .finish_recording_as_picture(None)
        .ok_or_else(|| Error("Could not record DOM".into()))
}
fn numbers(s: &str) -> Vec<f32> {
    s.split(|c: char| c.is_whitespace() || c == ',' || c == '(' || c == ')')
        .filter_map(|v| v.parse().ok())
        .collect()
}
fn matrix(v: &[f32]) -> Matrix {
    Matrix::new_all(v[0], v[2], v[4], v[1], v[3], v[5], 0.0, 0.0, 1.0)
}
#[derive(Default)]
struct SvgCache {
    images: HashMap<String, HashMap<(u32, u32), Image>>,
    bytes: usize,
}

impl SvgCache {
    fn draw(
        &mut self,
        canvas: &Canvas,
        resource: &str,
        destination: Rect,
        rotation: f32,
    ) -> Result<(), Error> {
        let Some(start) = resource.find('<') else {
            return Ok(());
        };
        if destination.width() <= 0.0 || destination.height() <= 0.0 {
            return Ok(());
        }
        let markup = &resource[start..];
        let width = (destination.width() * 2.0).ceil() as u32;
        let height = (destination.height() * 2.0).ceil() as u32;
        if width == 0 || height == 0 || u64::from(width) * u64::from(height) > 16 * 1024 * 1024 {
            return Err(Error("SVG raster exceeds 16 megapixels".into()));
        }
        let size = (width, height);
        let image = match self.images.get(markup).and_then(|sizes| sizes.get(&size)) {
            Some(image) => image.clone(),
            None => {
                let image = rasterize_svg(markup, width, height)?;
                const CACHE_BYTES: usize = 32 * 1024 * 1024;
                let bytes = (width as usize * height as usize * 4).saturating_add(markup.len());
                if bytes <= CACHE_BYTES {
                    if self.bytes + bytes > CACHE_BYTES {
                        self.images.clear();
                        self.bytes = 0;
                    }
                    self.images
                        .entry(markup.to_owned())
                        .or_default()
                        .insert(size, image.clone());
                    self.bytes += bytes;
                }
                image
            }
        };
        let save = canvas.save();
        canvas.rotate(rotation, Some(destination.center()));
        // Combine the 2x raster samples at CSS pixel scale. Nearest sampling
        // drops three out of four samples and leaves jagged paths and text.
        canvas.draw_image_rect_with_sampling_options(
            &image,
            None,
            destination,
            skia_safe::FilterMode::Linear,
            &Paint::default(),
        );
        canvas.restore_to_count(save);
        Ok(())
    }
}

fn rasterize_svg(markup: &str, width: u32, height: u32) -> Result<Image, Error> {
    // rust-skia's SVG feature pulls in a second HarfBuzz, which conflicts with FerroUI.
    // Rasterize SVG with resvg instead, then retain the image in the Skia picture.
    // SVG commands occur in every document update. Share the system font scan
    // across them so compiling a scene does not block the UI on repeated disk I/O.
    static SYSTEM_FONTS: OnceLock<Arc<resvg::usvg::fontdb::Database>> = OnceLock::new();
    let fontdb = SYSTEM_FONTS.get_or_init(|| {
        let mut fonts = resvg::usvg::fontdb::Database::new();
        fonts.load_system_fonts();
        Arc::new(fonts)
    });
    let options = resvg::usvg::Options {
        fontdb: Arc::clone(fontdb),
        ..Default::default()
    };
    let tree = resvg::usvg::Tree::from_str(markup, &options)
        .map_err(|e| Error(format!("Invalid SVG: {e}")))?;
    let mut pixels = resvg::tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| Error("Could not allocate SVG raster".into()))?;
    let size = tree.size();
    let scale = (width as f32 / size.width()).min(height as f32 / size.height());
    let transform = resvg::tiny_skia::Transform::from_row(
        scale,
        0.0,
        0.0,
        scale,
        (width as f32 - size.width() * scale) * 0.5,
        (height as f32 - size.height() * scale) * 0.5,
    );
    resvg::render(&tree, transform, &mut pixels.as_mut());
    let info = skia_safe::ImageInfo::new(
        (width as i32, height as i32),
        skia_safe::ColorType::RGBA8888,
        skia_safe::AlphaType::Premul,
        None,
    );
    skia_safe::images::raster_from_data(
        &info,
        skia_safe::Data::new_copy(pixels.data()),
        width as usize * 4,
    )
    .ok_or_else(|| Error("Could not create SVG image".into()))
}
fn color(s: &str) -> Color {
    s.parse::<csscolorparser::Color>()
        .map(|c| {
            let [r, g, b, a] = c.to_rgba8();
            Color::from_argb(a, r, g, b)
        })
        .unwrap_or(Color::BLACK)
}
fn split_components(s: &str) -> Vec<&str> {
    let (mut depth, mut start) = (0, 0);
    let mut parts = vec![];
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(s[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(s[start..].trim());
    parts
}
fn direction(value: &str, r: Rect) -> Option<(f32, f32)> {
    // A diagonal's perpendicular crosses the two adjacent corners (CSS Images 3).
    let corner = |x: f32, y: f32| {
        let n = r.height().hypot(r.width()).max(f32::EPSILON);
        (x * r.height() / n, y * r.width() / n)
    };
    Some(match value {
        "to top" => (0., -1.),
        "to right" => (1., 0.),
        "to bottom" => (0., 1.),
        "to left" => (-1., 0.),
        "to bottom right" | "to right bottom" => corner(1., 1.),
        "to top left" | "to left top" => corner(-1., -1.),
        "to bottom left" | "to left bottom" => corner(-1., 1.),
        "to top right" | "to right top" => corner(1., -1.),
        _ => {
            let a = turns(value)? * std::f32::consts::TAU;
            (a.sin(), -a.cos())
        }
    })
}

fn turns(value: &str) -> Option<f32> {
    if value == "0" {
        return Some(0.);
    }
    [
        ("deg", 360.),
        ("grad", 400.),
        ("rad", std::f32::consts::TAU),
        ("turn", 1.),
    ]
    .into_iter()
    .find_map(|(unit, divisor)| {
        let n = value.strip_suffix(unit)?.parse::<f32>().ok()? / divisor;
        n.is_finite().then_some(n)
    })
}

fn percent(value: &str) -> Option<f32> {
    let n = value.strip_suffix('%')?.parse::<f32>().ok()? / 100.;
    n.is_finite().then_some(n)
}

fn gradient_stops(parts: &[&str], length: f32) -> Option<(Vec<skia_safe::Color4f>, Vec<f32>)> {
    parse_stops(parts, |token| {
        percent(token).or_else(|| {
            if token == "0" {
                return Some(0.);
            }
            let n = token.strip_suffix("px")?.parse::<f32>().ok()? / length;
            n.is_finite().then_some(n)
        })
    })
}

// A two-position stop expands to two equal colors before distributing
// unspecified stops. Only split off trailing positions, preserving rgb(...)
// and other color functions that can contain spaces.
fn parse_stops(
    parts: &[&str],
    position: impl Fn(&str) -> Option<f32>,
) -> Option<(Vec<skia_safe::Color4f>, Vec<f32>)> {
    if parts.len() < 2 {
        return None;
    }
    let split = |s: &str| {
        let (prefix, token) = s.rsplit_once(char::is_whitespace)?;
        Some((prefix.trim_end().len(), position(token)?))
    };
    let mut colors = vec![];
    let mut positions = vec![];
    for &stop in parts {
        let mut value = stop;
        let last = split(value).map(|(len, pos)| {
            value = &value[..len];
            pos
        });
        let first = last.and_then(|_| split(value)).map(|(len, pos)| {
            value = &value[..len];
            pos
        });
        let [r, g, b, a] = value.parse::<csscolorparser::Color>().ok()?.to_rgba8();
        let color = skia_safe::Color4f::from(Color::from_argb(a, r, g, b));
        if let Some(pos) = first {
            colors.push(color);
            positions.push(Some(pos));
        }
        colors.push(color);
        positions.push(last);
    }
    positions[0].get_or_insert(0.);
    positions.last_mut()?.get_or_insert(1.);
    let mut previous = 0;
    for i in 1..positions.len() {
        if let Some(pos) = positions[i] {
            let start = positions[previous]?;
            let end = pos.max(start);
            for (offset, stop) in positions[previous + 1..i].iter_mut().enumerate() {
                *stop = Some(start + (end - start) * (offset + 1) as f32 / (i - previous) as f32);
            }
            positions[i] = Some(end);
            previous = i;
        }
    }
    Some((colors, positions.into_iter().collect::<Option<Vec<_>>>()?))
}

fn conic_gradient(s: &str, r: Rect) -> Option<skia_safe::Shader> {
    let s = s.strip_prefix("conic-gradient(")?.strip_suffix(')')?;
    let parts = split_components(s);
    let mut stops = parts.as_slice();
    let mut angle = 0.;
    let mut center = r.center();
    if parts[0].starts_with("from ") || parts[0].starts_with("at ") {
        let mut tokens = parts[0].split_whitespace().peekable();
        if tokens.peek() == Some(&"from") {
            tokens.next();
            angle = turns(tokens.next()?)?.rem_euclid(1.) * 360.;
        }
        if let Some(keyword) = tokens.next() {
            if keyword != "at" {
                return None;
            }
            match tokens.collect::<Vec<_>>().as_slice() {
                ["center"] => {}
                [x, y] => {
                    center = Point::new(
                        r.left + percent(x)? * r.width(),
                        r.top + percent(y)? * r.height(),
                    )
                }
                _ => return None,
            }
        }
        stops = &parts[1..];
    }
    let (colors, positions) = parse_stops(stops, |p| percent(p).or_else(|| turns(p)))?;
    // Skia starts on the positive x axis. CSS starts at twelve o'clock.
    let rotation = Matrix::rotate_deg_pivot(angle - 90., center);
    use skia_safe::gradient::{Colors, Gradient, Interpolation};
    skia_safe::gradient::shaders::sweep_gradient(
        center,
        (0., 360.),
        &Gradient::new(
            Colors::new(&colors, Some(&positions), skia_safe::TileMode::Clamp, None),
            Interpolation {
                in_premul: skia_safe::gradient::interpolation::InPremul::Yes,
                ..Default::default()
            },
        ),
        &rotation,
    )
}

fn radial_length(value: &str, axis: f32) -> Option<f32> {
    let n = if value == "0" {
        0.
    } else if let Some(px) = value.strip_suffix("px") {
        px.parse().ok()?
    } else {
        percent(value)? * axis
    };
    n.is_finite().then_some(n)
}

// CSS Images 3. Percent radii are relative to the corresponding box axis.
// Resolve the center in box space before translating it to the canvas.
fn radial_geometry(preamble: &str, r: Rect) -> Option<(Point, f32, f32)> {
    let tokens = preamble.split_whitespace().collect::<Vec<_>>();
    let (size, position) = tokens.split_at(
        tokens
            .iter()
            .position(|&s| s == "at")
            .unwrap_or(tokens.len()),
    );
    let (w, h) = (r.width(), r.height());
    let horizontal = |s: &str| match s {
        "left" => Some(0.),
        "center" => Some(w / 2.),
        "right" => Some(w),
        _ => radial_length(s, w),
    };
    let vertical = |s: &str| match s {
        "top" => Some(0.),
        "center" => Some(h / 2.),
        "bottom" => Some(h),
        _ => radial_length(s, h),
    };
    let (x, y) = match position {
        [] => (w / 2., h / 2.),
        ["at", "top" | "bottom"] => (w / 2., vertical(position[1])?),
        ["at", a] => (horizontal(a)?, h / 2.),
        ["at", a @ ("top" | "bottom"), b @ ("left" | "center" | "right")] => {
            (horizontal(b)?, vertical(a)?)
        }
        ["at", a, b] => (horizontal(a)?, vertical(b)?),
        _ => return None,
    };
    let (shape, size) = match size {
        [shape @ ("circle" | "ellipse"), rest @ ..]
        | [rest @ .., shape @ ("circle" | "ellipse")] => (*shape, rest),
        _ => ("", size),
    };
    let (rx, ry) = match size {
        [] | ["closest-side" | "farthest-side" | "closest-corner" | "farthest-corner"] => {
            let extent = size.first().copied().unwrap_or("farthest-corner");
            let choose = if extent.starts_with("closest") {
                f32::min
            } else {
                f32::max
            };
            let dx = choose(x.abs(), (w - x).abs());
            let dy = choose(y.abs(), (h - y).abs());
            let corner = extent.ends_with("corner");
            if shape == "circle" {
                let radius = if corner { dx.hypot(dy) } else { choose(dx, dy) };
                (radius, radius)
            } else {
                // A corner-sized ellipse keeps the side-sized aspect ratio.
                let scale = if corner { std::f32::consts::SQRT_2 } else { 1. };
                (dx * scale, dy * scale)
            }
        }
        [length] if shape != "ellipse" && !length.ends_with('%') => {
            let radius = radial_length(length, w)?;
            (radius, radius)
        }
        [a, b] if shape != "circle" => (radial_length(a, w)?, radial_length(b, h)?),
        _ => return None,
    };
    let center = Point::new(r.left + x, r.top + y);
    (center.x.is_finite()
        && center.y.is_finite()
        && rx.is_finite()
        && ry.is_finite()
        && rx > 0.
        && ry > 0.)
        .then_some((center, rx, ry))
}

fn radial_gradient(s: &str, r: Rect) -> Option<skia_safe::Shader> {
    let s = s.strip_prefix("radial-gradient(")?.strip_suffix(')')?;
    let parts = split_components(s);
    let first = *parts.first()?;
    if first.is_empty() {
        return None;
    }
    let (geometry, stops) = match radial_geometry(first, r) {
        Some(geometry) => (geometry, &parts[1..]),
        None => (radial_geometry("", r)?, parts.as_slice()),
    };
    let (center, rx, ry) = geometry;
    // CSS lengths along the gradient ray use the horizontal radius.
    let (colors, positions) = gradient_stops(stops, rx)?;
    let local = Matrix::new_all(rx, 0., center.x, 0., ry, center.y, 0., 0., 1.);
    use skia_safe::gradient::{Colors, Gradient, Interpolation};
    skia_safe::gradient::shaders::radial_gradient(
        ((0., 0.), 1.),
        &Gradient::new(
            Colors::new(&colors, Some(&positions), skia_safe::TileMode::Clamp, None),
            Interpolation {
                in_premul: skia_safe::gradient::interpolation::InPremul::Yes,
                ..Default::default()
            },
        ),
        &local,
    )
}

fn linear_gradient(s: &str, r: Rect) -> Option<skia_safe::Shader> {
    let s = s.strip_prefix("linear-gradient(")?.strip_suffix(')')?;
    let mut parts = split_components(s);
    let d = if let Some(dir) = direction(parts[0], r) {
        parts.remove(0);
        dir
    } else {
        (0., 1.)
    };
    let half = (r.width() * d.0.abs() + r.height() * d.1.abs()) * 0.5;
    let (colors, positions) = gradient_stops(&parts, 2. * half)?;
    let center = r.center();
    use skia_safe::gradient::{Colors, Gradient, Interpolation};
    skia_safe::gradient::shaders::linear_gradient(
        (
            (center.x - d.0 * half, center.y - d.1 * half),
            (center.x + d.0 * half, center.y + d.1 * half),
        ),
        &Gradient::new(
            Colors::new(&colors, Some(&positions), skia_safe::TileMode::Clamp, None),
            Interpolation {
                in_premul: skia_safe::gradient::interpolation::InPremul::Yes,
                ..Default::default()
            },
        ),
        None,
    )
}

#[derive(Clone)]
struct State {
    fill: String,
    stroke: String,
    width: f32,
    alpha: f32,
    font: String,
    align: String,
    baseline: String,
    blend: BlendMode,
    cap: skia_safe::paint::Cap,
    join: skia_safe::paint::Join,
    miter: f32,
    dash: Vec<f32>,
    dash_offset: f32,
    shadow: Color,
    blur: f32,
    shadow_x: f32,
    shadow_y: f32,
}
impl Default for State {
    fn default() -> Self {
        Self {
            fill: "black".into(),
            stroke: "black".into(),
            width: 1.0,
            alpha: 1.0,
            font: "10px sans-serif".into(),
            align: "start".into(),
            baseline: "alphabetic".into(),
            blend: BlendMode::SrcOver,
            cap: skia_safe::paint::Cap::Butt,
            join: skia_safe::paint::Join::Miter,
            miter: 10.0,
            dash: vec![],
            dash_offset: 0.0,
            shadow: Color::TRANSPARENT,
            blur: 0.0,
            shadow_x: 0.0,
            shadow_y: 0.0,
        }
    }
}
impl State {
    fn paint(&self, fill: bool) -> Paint {
        let mut p = paint(color(if fill { &self.fill } else { &self.stroke }));
        p.set_alpha_f(p.alpha_f() * self.alpha)
            .set_blend_mode(self.blend);
        if !fill {
            p.set_style(skia_safe::paint::Style::Stroke)
                .set_stroke_width(self.width)
                .set_stroke_cap(self.cap)
                .set_stroke_join(self.join)
                .set_stroke_miter(self.miter);
            if !self.dash.is_empty() {
                let mut dash = self.dash.clone();
                if !dash.len().is_multiple_of(2) {
                    dash.extend(self.dash.iter().copied());
                }
                p.set_path_effect(skia_safe::PathEffect::dash(&dash, self.dash_offset));
            }
        }
        if self.shadow.a() != 0 {
            p.set_image_filter(skia_safe::image_filters::drop_shadow(
                (self.shadow_x, self.shadow_y),
                (self.blur * 0.5, self.blur * 0.5),
                self.shadow,
                None,
                None,
                None,
            ));
        }
        p
    }
}
fn canvas_layer(
    scene: &Scene,
    l: &Layer,
    layers: &BTreeMap<u32, RetainedLayer>,
    svg: &mut SvgCache,
    fonts: &crate::FontSet,
) -> Result<Picture, Error> {
    let mut recorder = PictureRecorder::new();
    let canvas = recorder.begin_recording(
        Rect::from_wh(l.bitmap_width.max(1) as f32, l.bitmap_height.max(1) as f32),
        false,
    );
    let root = canvas.save();
    let mut state = State::default();
    let mut stack = vec![];
    let mut path = PathBuilder::new();
    for c in &scene.canvas[l.command_offset as usize..(l.command_offset + l.command_count) as usize]
    {
        // Generated from the ABI union: every command initializes its eight doubles.
        let v = unsafe { c.data.values }.map(|n| n as f32);
        let resource = scene.layer_string(l, c.resource_id);
        let r = Rect::from_xywh(v[0], v[1], v[2], v[3]);
        let before = canvas.local_to_device_as_3x3();
        match c.kind {
            1 => {
                stack.push(state.clone());
                canvas.save();
            }
            2 => {
                if let Some(s) = stack.pop() {
                    state = s;
                    canvas.restore();
                }
            }
            3 => {
                canvas.reset_matrix();
            }
            4 => {
                canvas.set_matrix(&M44::from(matrix(&v)));
            }
            5 => {
                canvas.concat(&matrix(&v));
            }
            6 => {
                canvas.translate((v[0], v[1]));
            }
            7 => {
                canvas.scale((v[0], v[1]));
            }
            8 => {
                canvas.rotate(v[0].to_degrees(), None);
            }
            9 => {
                path = PathBuilder::new();
            }
            10 => {
                path.close();
            }
            11 => {
                path.move_to((v[0], v[1]));
            }
            12 => {
                path.line_to((v[0], v[1]));
            }
            13 => {
                path.cubic_to((v[0], v[1]), (v[2], v[3]), (v[4], v[5]));
            }
            14 => {
                path.quad_to((v[0], v[1]), (v[2], v[3]));
            }
            15 => {
                arc(&mut path, &v, false);
            }
            16 => {
                path.arc_to_tangent((v[0], v[1]), (v[2], v[3]), v[4].max(0.0));
            }
            17 => {
                path.add_rect(r, None, None);
            }
            18 => {
                path.set_fill_type(if c.flags & (1 << 16) != 0 {
                    PathFillType::EvenOdd
                } else {
                    PathFillType::Winding
                });
                canvas.clip_path(&path.snapshot(), ClipOp::Intersect, true);
            }
            19 => {
                state.dash = v[1..1 + v[0].clamp(0.0, 7.0) as usize].to_vec();
            }
            20 | 21 => {
                path.set_fill_type(if c.flags & (1 << 16) != 0 {
                    PathFillType::EvenOdd
                } else {
                    PathFillType::Winding
                });
                canvas.draw_path(&path.snapshot(), &state.paint(c.kind == 21));
            }
            22 | 23 => {
                canvas.draw_rect(r, &state.paint(c.kind == 22));
            }
            24 => {
                let mut p = Paint::default();
                p.set_blend_mode(BlendMode::Clear);
                canvas.draw_rect(r, &p);
            }
            25 | 26 => {
                let (size, family) = font(&state.font);
                let p = state.paint(c.kind == 25);
                let para = crate::text::paragraph(fonts, resource, &family, size, 400, 0.0, 0.0);
                let width = para.max_intrinsic_width();
                let x = v[0]
                    + match state.align.as_str() {
                        "center" => -width * 0.5,
                        "right" | "end" => -width,
                        _ => 0.0,
                    };
                let y = v[1]
                    - match state.baseline.as_str() {
                        "top" | "hanging" => 0.0,
                        "middle" => para.height() * 0.5,
                        "bottom" | "ideographic" => para.height(),
                        _ => para.alphabetic_baseline(),
                    };
                let save = canvas.save();
                if c.flags & (1 << 17) != 0 && v[2] > 0.0 && width > v[2] {
                    canvas.translate((v[0], 0.0));
                    canvas.scale((v[2] / width, 1.0));
                    canvas.translate((-v[0], 0.0));
                }
                para.paint(canvas, (x, y), &p);
                canvas.restore_to_count(save);
            }
            27 => {
                if let Some(source) = layers.get(&c.resource_id) {
                    if v[2] != 0.0 && v[3] != 0.0 {
                        let save = canvas.save();
                        canvas.clip_rect(
                            Rect::from_xywh(v[4], v[5], v[6], v[7]),
                            ClipOp::Intersect,
                            false,
                        );
                        canvas.translate((v[4], v[5]));
                        canvas.scale((v[6] / v[2], v[7] / v[3]));
                        canvas.translate((-v[0], -v[1]));
                        canvas.draw_picture(&source.picture, None, Some(&state.paint(true)));
                        canvas.restore_to_count(save);
                    }
                }
            }
            28 | 29 => {
                if let Some(path) = Path::from_svg(resource) {
                    canvas.draw_path(&path, &state.paint(c.kind == 28));
                }
            }
            30 => {
                arc(&mut path, &v, true);
            }
            31 => {
                if v[2] != 0.0 && v[3] != 0.0 {
                    let save = canvas.save();
                    canvas.clip_rect(
                        Rect::from_xywh(v[4], v[5], v[6], v[7]),
                        ClipOp::Intersect,
                        false,
                    );
                    canvas.translate((v[4], v[5]));
                    canvas.scale((v[6] / v[2], v[7] / v[3]));
                    canvas.translate((-v[0], -v[1]));
                    let vb = numbers(resource.split('\t').next().unwrap_or(""));
                    if vb.len() >= 4 {
                        svg.draw(canvas, resource, Rect::from_wh(vb[2], vb[3]), 0.0)?;
                    }
                    canvas.restore_to_count(save);
                }
            }
            40 => state.fill = resource.into(),
            41 => state.stroke = resource.into(),
            42 => state.width = v[0],
            43 => {
                state.cap = match resource {
                    "round" => skia_safe::paint::Cap::Round,
                    "square" => skia_safe::paint::Cap::Square,
                    _ => skia_safe::paint::Cap::Butt,
                }
            }
            44 => {
                state.join = match resource {
                    "round" => skia_safe::paint::Join::Round,
                    "bevel" => skia_safe::paint::Join::Bevel,
                    _ => skia_safe::paint::Join::Miter,
                }
            }
            45 => state.miter = v[0],
            46 => state.alpha = v[0].clamp(0.0, 1.0),
            47 => state.dash_offset = v[0],
            48 => state.font = resource.into(),
            49 => state.align = resource.into(),
            50 => state.baseline = resource.into(),
            51 | 52 => {} // Sampling options do not affect vector pictures.
            53 => state.blend = blend(resource)?,
            54 => state.shadow = color(resource),
            55 => state.blur = v[0].max(0.0),
            56 => state.shadow_x = v[0],
            57 => state.shadow_y = v[0],
            _ => return Err(unsupported("Canvas2D", c.kind)),
        }
        // Canvas paths are fixed in device space at construction, unlike Skia paths.
        if matches!(c.kind, 2..=8) {
            let after = canvas.local_to_device_as_3x3();
            if let Some(inv) = after.invert() {
                path.transform(&Matrix::concat(&inv, &before));
            }
        }
    }
    canvas.restore_to_count(root);
    recorder
        .finish_recording_as_picture(None)
        .ok_or_else(|| Error("Could not record canvas".into()))
}
fn font(s: &str) -> (f32, String) {
    let Some(pos) = s.find("px") else {
        return (10.0, "sans-serif".into());
    };
    let size = s[..pos]
        .split_whitespace()
        .last()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10.0);
    (size, s[pos + 2..].trim().to_string())
}
fn arc(path: &mut PathBuilder, v: &[f32; 8], ellipse: bool) {
    let (rx, ry, rotation, start, end, ccw) = if ellipse {
        (v[2], v[3], v[4], v[5], v[6], v[7] != 0.0)
    } else {
        (v[2], v[2], 0.0, v[3], v[4], v[5] != 0.0)
    };
    if rx < 0.0 || ry < 0.0 {
        return;
    }
    let tau = std::f32::consts::TAU;
    let raw = end - start;
    let sweep = if !ccw && raw >= tau {
        tau
    } else if ccw && -raw >= tau {
        -tau
    } else if ccw {
        -(-raw).rem_euclid(tau)
    } else {
        raw.rem_euclid(tau)
    };
    let mut arc = PathBuilder::new();
    arc.arc_to(
        Rect::from_xywh(-rx, -ry, rx * 2.0, ry * 2.0),
        start.to_degrees(),
        sweep.to_degrees(),
        true,
    );
    let mut m = Matrix::rotate_deg(rotation.to_degrees());
    m.post_translate((v[0], v[1]));
    arc.transform(&m);
    path.add_path(&arc.snapshot(), Some(skia_safe::path::AddPathMode::Extend));
}
fn blend(s: &str) -> Result<BlendMode, Error> {
    Ok(match s {
        "source-over" => BlendMode::SrcOver,
        "source-in" => BlendMode::SrcIn,
        "source-out" => BlendMode::SrcOut,
        "source-atop" => BlendMode::SrcATop,
        "destination-over" => BlendMode::DstOver,
        "destination-in" => BlendMode::DstIn,
        "destination-out" => BlendMode::DstOut,
        "destination-atop" => BlendMode::DstATop,
        "copy" => BlendMode::Src,
        "xor" => BlendMode::Xor,
        "lighter" => BlendMode::Plus,
        "multiply" => BlendMode::Multiply,
        "screen" => BlendMode::Screen,
        "overlay" => BlendMode::Overlay,
        "darken" => BlendMode::Darken,
        "lighten" => BlendMode::Lighten,
        "color-dodge" => BlendMode::ColorDodge,
        "color-burn" => BlendMode::ColorBurn,
        "hard-light" => BlendMode::HardLight,
        "soft-light" => BlendMode::SoftLight,
        "difference" => BlendMode::Difference,
        "exclusion" => BlendMode::Exclusion,
        "hue" => BlendMode::Hue,
        "saturation" => BlendMode::Saturation,
        "color" => BlendMode::Color,
        "luminosity" => BlendMode::Luminosity,
        _ => return Err(Error(format!("Unsupported composite mode {s}"))),
    })
}

const ROUNDED_BORDER_COLOR_PARTITION: u32 = 1 << 27;
const ROUNDED_BORDER_SIDE_SHIFT: u32 = 28;

fn draw_rounded_border(canvas: &Canvas, rounded: &RRect, flags: u32, paint: &Paint) {
    let sides = flags >> ROUNDED_BORDER_SIDE_SHIFT;
    if sides == 0 || flags & ROUNDED_BORDER_COLOR_PARTITION == 0 {
        canvas.draw_rrect(rounded, paint);
        return;
    }

    // The native scene emits one rounded stroke per color. Clip each stroke
    // to its assigned sides, as in the Avalonia presenter.
    let half_stroke = paint.stroke_width() * 0.5;
    let outer = rounded.rect().with_outset((half_stroke, half_stroke));
    let corners = [
        (outer.left, outer.top),
        (outer.right, outer.top),
        (outer.right, outer.bottom),
        (outer.left, outer.bottom),
    ];
    let mut wedges = PathBuilder::new();
    for (index, &corner) in corners.iter().enumerate() {
        if sides & (1 << index) != 0 {
            wedges.move_to(corner);
            wedges.line_to(corners[(index + 1) % corners.len()]);
            wedges.line_to(outer.center());
            wedges.close();
        }
    }
    let save = canvas.save();
    canvas.clip_path(&wedges.snapshot(), ClipOp::Intersect, true);
    canvas.draw_rrect(rounded, paint);
    canvas.restore_to_count(save);
}

fn rounded_at(scene: &Scene, index: usize) -> RRect {
    let c = &scene.commands[index];
    let mut x = [
        c.radius_top_left,
        c.radius_top_right,
        c.radius_bottom_right,
        c.radius_bottom_left,
    ];
    let metadata = index
        .checked_sub(1)
        .map(|i| &scene.commands[i])
        .filter(|m| m.kind == 32 && m.node_id == c.node_id && rect(m) == rect(c));
    if metadata.is_none() && matches!(c.kind, 7 | 8 | 10 | 11) && x.iter().all(|v| *v <= 0.0) {
        x.fill((c.flags >> 16) as f32 / 100.0);
    }
    let y = metadata
        .map(|m| {
            [
                m.radius_top_left,
                m.radius_top_right,
                m.radius_bottom_right,
                m.radius_bottom_left,
            ]
        })
        .unwrap_or(x);
    RRect::new_rect_radii(
        rect(c),
        &std::array::from_fn(|i| Point::new(x[i].max(0.0), y[i].max(0.0))),
    )
}
fn border_polygon(canvas: &Canvas, c: &Command, p: &Paint) {
    let r = rect(c);
    let inner = Rect::new(
        r.left + c.radius_bottom_left.clamp(0.0, c.width),
        r.top + c.radius_top_left.clamp(0.0, c.height),
        r.right - c.radius_top_right.clamp(0.0, c.width),
        r.bottom - c.radius_bottom_right.clamp(0.0, c.height),
    );
    let points = match c.flags {
        1 => [
            (r.left, r.top),
            (r.right, r.top),
            (inner.right, inner.top),
            (inner.left, inner.top),
        ],
        2 => [
            (r.right, r.top),
            (r.right, r.bottom),
            (inner.right, inner.bottom),
            (inner.right, inner.top),
        ],
        4 => [
            (r.right, r.bottom),
            (r.left, r.bottom),
            (inner.left, inner.bottom),
            (inner.right, inner.bottom),
        ],
        8 => [
            (r.left, r.bottom),
            (r.left, r.top),
            (inner.left, inner.top),
            (inner.left, inner.bottom),
        ],
        _ => return,
    };
    let mut path = PathBuilder::new();
    path.move_to(points[0]);
    for p in &points[1..] {
        path.line_to(*p);
    }
    path.close();
    canvas.draw_path(&path.snapshot(), p);
}

fn compile_layer(
    index: usize,
    scene: &Scene,
    layers: &mut BTreeMap<u32, RetainedLayer>,
    states: &mut [u8],
    svg: &mut SvgCache,
    fonts: &crate::FontSet,
) -> Result<(), Error> {
    let l = &scene.layers[index];
    if states[index] != 0 || l.flags & 2 != 0 {
        return Ok(());
    }
    states[index] = 1;
    for c in &scene.canvas[l.command_offset as usize..(l.command_offset + l.command_count) as usize]
    {
        if c.kind == 27 && c.resource_id != l.node_id {
            if let Some(source) = scene
                .layers
                .iter()
                .position(|other| other.node_id == c.resource_id)
            {
                compile_layer(source, scene, layers, states, svg, fonts)?;
            }
        }
    }
    let picture = canvas_layer(scene, l, layers, svg, fonts)?;
    layers.insert(l.node_id, RetainedLayer { meta: *l, picture });
    states[index] = 2;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi;
    #[test]
    fn css_corners_follow_the_box_and_missing_stops_interpolate() {
        let r = Rect::from_wh(400., 300.);
        assert_eq!(direction("to bottom right", r), Some((0.6, 0.8)));
        assert_eq!(direction("to left top", r), Some((-0.6, -0.8)));
        let (_, pos) =
            gradient_stops(&["red", "blue", "black 60%", "white 100px", "purple"], 200.).unwrap();
        assert_eq!(pos, vec![0., 0.3, 0.6, 0.6, 1.]);
        assert!(linear_gradient("linear-gradient(.25turn, red, blue)", r).is_some());
    }

    #[test]
    fn conic_gradients_start_at_top_and_preserve_hard_stops() {
        let mut s = scene(1, 0, 3);
        s.strings.push(crate::scene::Resource::Text("webscene-bg-v2\tconic-gradient(rgb(255, 0, 0) 0% 90deg, blue 25% 1turn)\trepeat\t0% 0%\tauto".into()));
        s.commands.push(Command {
            kind: 21,
            width: 40.,
            height: 40.,
            ..Default::default()
        });
        let mut r = Renderer::default();
        r.apply(&s).unwrap();
        assert_eq!(pixel(&r, 32, 8), Color::RED);
        assert_eq!(pixel(&r, 32, 21), Color::BLUE);
        assert_eq!(pixel(&r, 8, 8), Color::BLUE);
        let rect = Rect::from_wh(40., 40.);
        assert!(
            conic_gradient("conic-gradient(from .25turn at 50% 30%, red, blue)", rect).is_some()
        );
        assert!(conic_gradient("conic-gradient(from NaNdeg, red, blue)", rect).is_none());
    }

    #[test]
    fn radial_geometry_resolves_shape_position_and_extent_in_box_space() {
        let r = Rect::from_xywh(10., 20., 80., 40.);
        let at = Point::new(30., 50.);
        let sqrt2 = std::f32::consts::SQRT_2;
        for (spec, expected) in [
            ("", (Point::new(50., 40.), 40. * sqrt2, 20. * sqrt2)),
            ("at 25% 75%", (at, 60. * sqrt2, 30. * sqrt2)),
            ("ellipse 50% 12px at 20px 30px", (at, 40., 12.)),
            (
                "closest-corner ellipse at 25% 75%",
                (at, 20. * sqrt2, 10. * sqrt2),
            ),
            ("circle closest-side at 25% 75%", (at, 10., 10.)),
            (
                "circle 14px at bottom left",
                (Point::new(10., 60.), 14., 14.),
            ),
            ("farthest-side at top", (Point::new(50., 20.), 40., 40.)),
        ] {
            assert_eq!(radial_geometry(spec, r), Some(expected), "{spec}");
        }
        assert!(radial_gradient("radial-gradient(red, blue)", r).is_some());
        for spec in [
            "",
            "ellipse 4px",
            "circle 50%",
            "circle 10px 20px",
            "-2px",
            "0 0",
            "ellipse at",
            "at NaNpx 0",
        ] {
            assert!(
                radial_gradient(&format!("radial-gradient({spec}, red, blue)"), r).is_none(),
                "{spec}"
            );
        }
    }

    #[test]
    fn ellipse_uses_horizontal_radius_for_pixel_stops() {
        let mut s = scene(1, 0, 3);
        s.strings.push(crate::scene::Resource::Text("webscene-bg-v2\tradial-gradient(ellipse 16px 8px, red 0 8px, blue 8px 100%)\trepeat\t0% 0%\tauto".into()));
        s.commands.push(Command {
            kind: 21,
            width: 40.,
            height: 40.,
            ..Default::default()
        });
        let mut r = Renderer::default();
        r.apply(&s).unwrap();
        assert_eq!(pixel(&r, 26, 20), Color::RED);
        assert_eq!(pixel(&r, 20, 26), Color::BLUE);
        assert_eq!(pixel(&r, 29, 20), Color::BLUE);
    }

    #[test]
    fn transparent_background_and_layered_gradients() {
        let mut s = scene(1, 0, 3);
        s.strings.push(crate::scene::Resource::Text("webscene-bg-v2\tlinear-gradient(to bottom right, transparent, transparent),radial-gradient(circle at 25% 25%, red, transparent 50%),linear-gradient(blue,blue)\trepeat\t0% 0%\tauto".into()));
        s.commands.push(Command {
            kind: 21,
            width: 40.,
            height: 40.,
            rgba: 0,
            ..Default::default()
        });
        let picture = dom(
            &s,
            false,
            &mut SvgCache::default(),
            &crate::FontSet::default(),
        )
        .unwrap();
        let mut surface = skia_safe::surfaces::raster_n32_premul((40, 40)).unwrap();
        surface.canvas().draw_picture(picture, None, None);
        let pixels = surface.peek_pixels().unwrap();
        let center = pixels.get_color((10, 10));
        assert!(center.r() > 240 && center.a() == 255);
        assert_eq!(pixels.get_color((39, 39)), Color::BLUE);
    }

    fn scene(revision: u64, base: u64, flags: u32) -> Scene {
        Scene {
            header: ffi::webscene_scene_header {
                revision,
                base_revision: base,
                flags,
                viewport_width: 40.0,
                viewport_height: 40.0,
                ..Default::default()
            },
            commands: vec![],
            layers: vec![],
            canvas: vec![],
            strings: vec![],
        }
    }
    fn command(kind: u32, values: [f64; 8]) -> ffi::webscene_canvas_command {
        ffi::webscene_canvas_command {
            kind,
            data: ffi::webscene_canvas_command_data { values },
            ..Default::default()
        }
    }
    fn layer(id: u32, offset: u32, count: u32) -> Layer {
        Layer {
            node_id: id,
            flags: 1,
            command_offset: offset,
            command_count: count,
            width: 40.0,
            height: 40.0,
            bitmap_width: 40,
            bitmap_height: 40,
            ..Default::default()
        }
    }
    fn pixel(renderer: &Renderer, x: i32, y: i32) -> Color {
        let mut s = skia_safe::surfaces::raster_n32_premul((40, 40)).unwrap();
        s.canvas().clear(Color::TRANSPARENT);
        renderer.frame.draw(s.canvas());
        s.peek_pixels().unwrap().get_color((x, y))
    }
    #[test]
    fn polygon_clip_uses_object_bounds_and_clips_invalid_paths() {
        let mut s = scene(1, 0, 3);
        s.strings
            .push(crate::scene::Resource::Text("M0 0 L1 0 L0 1 Z".into()));
        s.commands.push(Command {
            kind: 12,
            flags: 0xb000_0000,
            x: 10.,
            y: 10.,
            width: 20.,
            height: 20.,
            ..Default::default()
        });
        s.commands.push(Command {
            kind: 9,
            rgba: 0xff0000ff,
            width: 40.,
            height: 40.,
            ..Default::default()
        });
        let mut r = Renderer::default();
        r.apply(&s).unwrap();
        assert_eq!(pixel(&r, 12, 12), Color::RED);
        assert_eq!(pixel(&r, 25, 25), Color::TRANSPARENT);
        assert_eq!(pixel(&r, 2, 2), Color::TRANSPARENT);
        s.strings[0] = crate::scene::Resource::Text("broken".into());
        r = Renderer::default();
        r.apply(&s).unwrap();
        assert_eq!(pixel(&r, 12, 12), Color::TRANSPARENT);
    }

    #[test]
    fn backdrop_blends_only_inside_its_bounds() {
        assert!(backdrop_filter("webscene-backdrop-v1\tblur=65").is_none());
        assert!(backdrop_filter("webscene-backdrop-v1\tblur=3;saturate=NaN").is_none());
        let mut s = scene(1, 0, 3);
        s.strings.push(crate::scene::Resource::Text(
            "webscene-backdrop-v1\tblur=3;saturate=1".into(),
        ));
        s.commands.push(Command {
            kind: 9,
            rgba: 0xff0000ff,
            width: 40.,
            height: 40.,
            ..Default::default()
        });
        s.commands.push(Command {
            kind: 9,
            rgba: 0x0000ffff,
            x: 20.,
            width: 20.,
            height: 40.,
            ..Default::default()
        });
        s.commands.push(Command {
            kind: 48,
            x: 5.,
            y: 5.,
            width: 30.,
            height: 30.,
            ..Default::default()
        });
        let mut r = Renderer::default();
        r.apply(&s).unwrap();
        assert_eq!(pixel(&r, 19, 1), Color::RED);
        let edge = pixel(&r, 19, 20);
        assert!(edge.r() > 0 && edge.b() > 0, "{edge:?}");
    }

    #[test]
    fn raster_scene_resources_survive_the_lease_and_respect_the_clip() {
        let mut source = skia_safe::surfaces::raster_n32_premul((4, 2)).unwrap();
        source.canvas().clear(Color::RED);
        let png = source
            .image_snapshot()
            .encode(None, skia_safe::EncodedImageFormat::PNG, None)
            .unwrap();
        let mut bytes = b"webscene-raster-v1\t".to_vec();
        bytes.extend_from_slice(png.as_bytes());
        let mut entry = ffi::webscene_scene_string {
            byte_offset: 0,
            byte_length: bytes.len() as u32,
        };
        let commands = [
            Command {
                kind: 12,
                x: 10.,
                y: 5.,
                width: 20.,
                height: 20.,
                ..Default::default()
            },
            Command {
                kind: 6,
                width: 40.,
                height: 30.,
                ..Default::default()
            },
            Command {
                kind: 13,
                ..Default::default()
            },
        ];
        let mut view = ffi::webscene_scene_view {
            abi_version: 2,
            struct_size: size_of::<ffi::webscene_scene_view>() as u32,
            header: ffi::webscene_scene_header {
                command_count: 3,
                ..scene(1, 0, 3).header
            },
            commands: commands.as_ptr(),
            strings: &entry,
            string_count: 1,
            string_bytes: bytes.as_ptr().cast(),
            string_byte_count: entry.byte_length,
            ..Default::default()
        };
        let owned = unsafe { Scene::copy(&view) }.unwrap();
        entry.byte_length = 20;
        view.strings = &entry;
        assert!(unsafe { Scene::copy(&view) }.is_err());
        drop(bytes);
        let mut renderer = Renderer::default();
        renderer.apply(&owned).unwrap();
        assert_eq!(pixel(&renderer, 15, 12), Color::RED);
        assert_eq!(pixel(&renderer, 5, 12), Color::TRANSPARENT);
    }

    #[test]
    fn svg_half_pixel_edge_preserves_coverage() {
        let mut surface = skia_safe::surfaces::raster_n32_premul((4, 4)).unwrap();
        surface.canvas().clear(Color::TRANSPARENT);
        SvgCache::default().draw(
            surface.canvas(),
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="4" height="4"><rect width="1.5" height="4"/></svg>"#,
            Rect::from_wh(4., 4.),
            0.,
        ).unwrap();
        let pixels = surface.peek_pixels().unwrap();
        assert_eq!(pixels.get_color((0, 1)).a(), 255);
        assert!((126..=129).contains(&pixels.get_color((1, 1)).a()));
        assert_eq!(pixels.get_color((2, 1)).a(), 0);
    }

    #[test]
    fn rounded_border_colors_paint_only_their_assigned_sides() {
        let mut s = scene(1, 0, 3);
        for (sides, color) in [(0b1001, 0x2962ffff), (0b0110, 0xf0f3faff)] {
            s.commands.push(Command {
                kind: 8,
                flags: ROUNDED_BORDER_COLOR_PARTITION | (sides << ROUNDED_BORDER_SIDE_SHIFT),
                x: 10.0,
                y: 10.0,
                width: 20.0,
                height: 20.0,
                rgba: color,
                radius_top_left: 10.0,
                radius_top_right: 10.0,
                radius_bottom_right: 10.0,
                radius_bottom_left: 10.0,
                stroke_width: 4.0,
                ..Default::default()
            });
        }
        let mut renderer = Renderer::default();
        renderer.apply(&s).unwrap();
        assert_eq!(pixel(&renderer, 20, 10), rgba(0x2962ffff));
        assert_eq!(pixel(&renderer, 10, 20), rgba(0x2962ffff));
        assert_eq!(pixel(&renderer, 30, 20), rgba(0xf0f3faff));
        assert_eq!(pixel(&renderer, 20, 30), rgba(0xf0f3faff));
        assert_eq!(pixel(&renderer, 20, 20), Color::TRANSPARENT);
    }
    #[test]
    fn clear_rect_is_isolated_from_dom_and_layer_removals_preserve_background() {
        let mut s = scene(1, 0, 3);
        s.commands.push(Command {
            kind: 1,
            width: 40.0,
            height: 40.0,
            rgba: 0xff0000ff,
            ..Default::default()
        });
        s.layers.push(layer(1, 0, 2));
        s.canvas
            .push(command(22, [0.0, 0.0, 40.0, 40.0, 0.0, 0.0, 0.0, 0.0]));
        s.canvas
            .push(command(24, [5.0, 5.0, 20.0, 20.0, 0.0, 0.0, 0.0, 0.0]));
        let mut renderer = Renderer::default();
        renderer.apply(&s).unwrap();
        assert_eq!(pixel(&renderer, 10, 10), Color::RED);
        assert_eq!(pixel(&renderer, 1, 1), Color::BLACK);
        let mut remove = scene(2, 1, 0);
        remove.layers.push(Layer {
            node_id: 1,
            flags: 2,
            ..Default::default()
        });
        renderer.apply(&remove).unwrap();
        assert_eq!(pixel(&renderer, 1, 1), Color::RED);
    }
    #[test]
    fn dependency_order_compiles_draw_image_source_before_destination() {
        let mut s = scene(1, 0, 1);
        s.layers = vec![layer(1, 0, 1), layer(2, 1, 1)];
        s.layers[1].width = 0.0; // offscreen source
        let mut draw = command(27, [0.0, 0.0, 40.0, 40.0, 0.0, 0.0, 40.0, 40.0]);
        draw.resource_id = 2;
        s.canvas = vec![
            draw,
            command(22, [0.0, 0.0, 40.0, 40.0, 0.0, 0.0, 0.0, 0.0]),
        ];
        let mut renderer = Renderer::default();
        renderer.apply(&s).unwrap();
        assert_eq!(pixel(&renderer, 10, 10), Color::BLACK);
    }
    #[test]
    fn rejected_revision_and_failed_compile_do_not_mutate_frame() {
        let mut renderer = Renderer::default();
        let mut initial = scene(1, 0, 3);
        initial.commands.push(Command {
            kind: 1,
            width: 40.0,
            height: 40.0,
            rgba: 0x00ff00ff,
            ..Default::default()
        });
        renderer.apply(&initial).unwrap();
        assert!(!renderer.accepts(&scene(3, 2, 0)));
        let mut invalid = scene(2, 1, 2);
        invalid.commands.push(Command {
            kind: 999,
            ..Default::default()
        });
        assert!(renderer.apply(&invalid).is_err());
        assert_eq!(pixel(&renderer, 1, 1), Color::GREEN);
        assert!(renderer.accepts(&scene(2, 1, 0)));
        let mut reset = scene(1, 0, 3);
        reset.commands.push(Command {
            kind: 1,
            width: 40.0,
            height: 40.0,
            rgba: 0xff0000ff,
            ..Default::default()
        });
        renderer.apply(&reset).unwrap();
        assert_eq!(pixel(&renderer, 1, 1), Color::RED);
    }
    #[test]
    fn path_coordinates_survive_transform_changes() {
        let mut s = scene(1, 0, 1);
        s.layers.push(layer(1, 0, 5));
        s.canvas = vec![
            command(9, [0.0; 8]),
            command(17, [0.0, 0.0, 10.0, 10.0, 0.0, 0.0, 0.0, 0.0]),
            command(6, [20.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
            command(21, [0.0; 8]),
            command(19, [0.0; 8]),
        ];
        let mut renderer = Renderer::default();
        renderer.apply(&s).unwrap();
        assert_eq!(pixel(&renderer, 5, 5), Color::BLACK);
        assert_eq!(pixel(&renderer, 25, 5), Color::TRANSPARENT);
    }
}
