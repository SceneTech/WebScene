//! Worker-safe text shaping. Uses the same HarfBuzz library as FerroUI, with font
//! tables supplied by Skia. No dispatcher or thread-local FerroUI services are used.
use harfbuzz_sys as hb;
use skia_safe::{
    Canvas, Font, FontMgr, FontStyle, Paint, Point, TextBlob, TextBlobBuilder, Typeface,
};
use std::{cell::RefCell, collections::HashMap, ffi::c_void};

#[derive(Clone)]
pub(crate) struct ShapedText {
    blob: Option<TextBlob>,
    pub(crate) average_width: f32,
    pub(crate) maximum_width: f32,
    width: f32,
    ascent: f32,
    descent: f32,
}
impl ShapedText {
    pub fn max_intrinsic_width(&self) -> f32 {
        self.width
    }
    pub fn alphabetic_baseline(&self) -> f32 {
        self.ascent
    }
    pub fn height(&self) -> f32 {
        self.ascent + self.descent
    }
    pub fn paint(&self, canvas: &Canvas, position: (f32, f32), paint: &Paint) {
        if let Some(blob) = &self.blob {
            canvas.draw_text_blob(blob, (position.0, position.1 + self.ascent), paint);
        }
    }
}

/// Faces private to one document. Register before creating the engine so that
/// native layout and the compositor see the same immutable font collection.
#[derive(Clone, Default)]
pub struct FontSet {
    faces: Vec<(String, i32, Typeface)>,
    generation: u64,
}

#[derive(Clone)]
struct SelectedFace {
    face: Typeface,
    embolden: bool,
}

impl SelectedFace {
    fn system(face: Typeface) -> Self {
        Self {
            face,
            embolden: false,
        }
    }
}

impl FontSet {
    /// Register trusted font bytes under the family and weight declared in CSS.
    /// Decoding support depends on the platform's Skia font manager.
    pub fn register(&mut self, family: &str, weight: i32, data: &[u8]) -> Result<(), crate::Error> {
        if family.trim().is_empty() || !(1..=1000).contains(&weight) {
            return Err(crate::Error("Invalid font family or weight".into()));
        }
        let face = FontMgr::default()
            .new_from_bytes(data, None)
            .ok_or_else(|| crate::Error(format!("Cannot decode font for {family}")))?;
        self.insert(family, weight, face);
        Ok(())
    }

    fn insert(&mut self, family: &str, weight: i32, face: Typeface) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        self.generation = NEXT.fetch_add(1, Ordering::Relaxed);
        self.faces.push((family.trim().into(), weight, face));
    }

    fn lookup(&self, family: &str, weight: i32) -> Option<SelectedFace> {
        self.faces
            .iter()
            .rev()
            .filter(|(name, _, _)| name.eq_ignore_ascii_case(family))
            // CSS Fonts 4 searches preferred directions before distance.
            // In particular a 600 request should use an available 700 face
            // ahead of a 500 face, regardless of registration order.
            .min_by_key(|(_, w, _)| {
                let tier = match weight {
                    ..400 => u8::from(*w > weight),
                    400..=500 if *w > 500 => 2,
                    _ => u8::from(*w < weight),
                };
                (tier, weight.abs_diff(*w))
            })
            .map(|(_, declared, face)| SelectedFace {
                face: face.clone(),
                // A missing bold face can be synthesized from a lighter
                // embedded face. Respect the CSS descriptor and avoid adding
                // another stroke when the supplied font is already bold.
                embolden: weight >= 600 && *declared < 600 && !face.is_bold(),
            })
    }
}

#[derive(Eq, Hash, PartialEq)]
struct TextKey {
    fonts: u64,
    text: String,
    family: String,
    size: u32,
    weight: i32,
    letter: u32,
    word: u32,
}

thread_local! {
    static SHAPED_TEXT: RefCell<HashMap<TextKey, ShapedText>> = RefCell::default();
}

pub(crate) fn paragraph(
    fonts: &FontSet,
    text: &str,
    family: &str,
    size: f32,
    weight: i32,
    letter: f32,
    word: f32,
) -> ShapedText {
    // Chart labels repeat across revisions. Limit both the number and size of cached runs.
    if text.len().saturating_add(family.len()) > 512 {
        return shape_paragraph(fonts, text, family, size, weight, letter, word);
    }
    let key = TextKey {
        fonts: fonts.generation,
        text: text.into(),
        family: family.into(),
        size: size.to_bits(),
        weight,
        letter: letter.to_bits(),
        word: word.to_bits(),
    };
    SHAPED_TEXT.with(|cache| {
        let mut cache = cache.borrow_mut();
        if let Some(shaped) = cache.get(&key) {
            return shaped.clone();
        }
        let shaped = shape_paragraph(fonts, text, family, size, weight, letter, word);
        if cache.len() >= 1024 {
            cache.clear();
        }
        cache.insert(key, shaped.clone());
        shaped
    })
}
fn shape_paragraph(
    fonts: &FontSet,
    text: &str,
    family: &str,
    size: f32,
    weight: i32,
    letter: f32,
    word: f32,
) -> ShapedText {
    let manager = FontMgr::default();
    let style = FontStyle::new(
        skia_safe::font_style::Weight::from(weight),
        skia_safe::font_style::Width::NORMAL,
        skia_safe::font_style::Slant::Upright,
    );
    let families: Vec<_> = family
        .split(',')
        .map(|f| generic_family(f.trim().trim_matches(['\'', '"'])))
        .collect();
    let select = |family: &&str| {
        fonts.lookup(family, weight).or_else(|| {
            manager
                .match_family_style(family, style)
                .map(SelectedFace::system)
        })
    };
    let primary = families.iter().find_map(select).or_else(|| {
        manager
            .match_family_style(generic_family("sans-serif"), style)
            .map(SelectedFace::system)
    });
    let Some(primary) = primary else {
        return ShapedText {
            blob: None,
            average_width: 0.0,
            maximum_width: 0.0,
            width: 0.0,
            ascent: 0.0,
            descent: 0.0,
        };
    };
    let size = if size.is_finite() { size.max(0.0) } else { 0.0 };
    let (_, metrics) = Font::new(primary.face.clone(), size).metrics();
    let (mut ascent, mut descent) = (-metrics.ascent, metrics.descent);
    let mut builder = TextBlobBuilder::new();
    let mut x = 0.0;
    let bidi = unicode_bidi::BidiInfo::new(text, None);
    for paragraph in &bidi.paragraphs {
        let (levels, runs) = bidi.visual_runs(paragraph, paragraph.range.clone());
        for run in runs {
            let rtl = levels[run.start].is_rtl();
            let slice = &text[run.clone()];
            // Keep contiguous text with one face together so HarfBuzz can shape clusters,
            // kerning and ligatures. Unsupported scalars use the platform fallback face.
            let mut segments: Vec<(usize, usize, SelectedFace)> = vec![];
            for (offset, ch) in slice.char_indices() {
                let face = if primary.face.unichar_to_glyph(ch as i32) != 0 {
                    primary.clone()
                } else {
                    families
                        .iter()
                        .filter_map(select)
                        .find(|f| f.face.unichar_to_glyph(ch as i32) != 0)
                        .or_else(|| {
                            manager
                                .match_family_style_character("", style, &[], ch as i32)
                                .map(SelectedFace::system)
                        })
                        .unwrap_or_else(|| primary.clone())
                };
                if let Some(last) = segments.last_mut().filter(|s| {
                    s.2.face.unique_id() == face.face.unique_id() && s.2.embolden == face.embolden
                }) {
                    last.1 = offset + ch.len_utf8();
                } else {
                    segments.push((offset, offset + ch.len_utf8(), face));
                }
            }
            if rtl {
                segments.reverse();
            }
            for (start, end, SelectedFace { face, embolden }) in segments {
                let mut font = Font::new(face.clone(), size);
                font.set_embolden(embolden);
                // Keep HarfBuzz fractional advances when Skia rasterizes glyphs.
                // Whole-pixel origins visibly change spacing at small UI sizes.
                font.set_subpixel(true);
                let (_, metrics) = font.metrics();
                ascent = ascent.max(-metrics.ascent);
                descent = descent.max(metrics.descent);
                let shaped = shape(&slice[start..end], &face, size, rtl, letter, word);
                let (glyphs, positions) = builder.alloc_run_pos(&font, shaped.len(), None);
                for (i, g) in shaped.iter().enumerate() {
                    glyphs[i] = g.glyph;
                    positions[i] = Point::new(x + g.x, g.y);
                    x += g.advance;
                }
            }
        }
    }
    ShapedText {
        blob: builder.make(),
        average_width: metrics.avg_char_width,
        maximum_width: metrics.max_char_width,
        width: x,
        ascent,
        descent,
    }
}
fn generic_family(f: &str) -> &str {
    match f {
        "sans-serif" | "system-ui" => {
            if cfg!(target_os = "windows") {
                "Segoe UI"
            } else if cfg!(target_os = "macos") {
                "Helvetica"
            } else {
                "DejaVu Sans"
            }
        }
        "serif" => {
            if cfg!(target_os = "windows") || cfg!(target_os = "macos") {
                "Times New Roman"
            } else {
                "DejaVu Serif"
            }
        }
        "monospace" => {
            if cfg!(target_os = "windows") {
                "Consolas"
            } else if cfg!(target_os = "macos") {
                "Menlo"
            } else {
                "DejaVu Sans Mono"
            }
        }
        _ => f,
    }
}
struct Glyph {
    glyph: u16,
    x: f32,
    y: f32,
    advance: f32,
}
struct HbFont {
    face: *mut hb::hb_face_t,
    font: *mut hb::hb_font_t,
    buffer: *mut hb::hb_buffer_t,
}
impl Drop for HbFont {
    fn drop(&mut self) {
        unsafe {
            hb::hb_buffer_destroy(self.buffer);
            hb::hb_font_destroy(self.font);
            hb::hb_face_destroy(self.face);
        }
    }
}
unsafe extern "C" fn table(
    _: *mut hb::hb_face_t,
    tag: u32,
    user: *mut c_void,
) -> *mut hb::hb_blob_t {
    // HarfBuzz calls this only while the face owns the boxed Skia typeface. Copy each
    // table into a HarfBuzz blob, so neither a Rust allocation nor a Skia Data is borrowed.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let face = &*(user as *const Typeface);
        let Some(data) = face.copy_table_data(tag) else {
            return hb::hb_blob_get_empty();
        };
        hb::hb_blob_create(
            data.as_ptr().cast(),
            data.len() as u32,
            hb::HB_MEMORY_MODE_DUPLICATE,
            std::ptr::null_mut(),
            None,
        )
    }))
    .unwrap_or(std::ptr::null_mut())
}
unsafe extern "C" fn drop_face(user: *mut c_void) {
    drop(Box::from_raw(user as *mut Typeface));
}
fn shape(
    text: &str,
    typeface: &Typeface,
    size: f32,
    rtl: bool,
    letter: f32,
    word: f32,
) -> Vec<Glyph> {
    if text.is_empty() {
        return vec![];
    }
    // All objects are local to this call. The callbacks own their font tables, and the
    // returned vector copies glyphs before HbFont destroys the native shaping buffer.
    unsafe {
        let face = hb::hb_face_create_for_tables(
            Some(table),
            Box::into_raw(Box::new(typeface.clone())).cast(),
            Some(drop_face),
        );
        let font = hb::hb_font_create(face);
        hb::hb_ot_font_set_funcs(font);
        hb::hb_font_set_scale(font, (size * 64.0) as i32, (size * 64.0) as i32);
        let buffer = hb::hb_buffer_create();
        let _guard = HbFont { face, font, buffer };
        hb::hb_buffer_add_utf8(
            buffer,
            text.as_ptr().cast(),
            text.len() as i32,
            0,
            text.len() as i32,
        );
        hb::hb_buffer_set_direction(
            buffer,
            if rtl {
                hb::HB_DIRECTION_RTL
            } else {
                hb::HB_DIRECTION_LTR
            },
        );
        hb::hb_buffer_guess_segment_properties(buffer);
        // CSS letter-spacing suppresses discretionary ligatures, preserving spacing slots.
        let feature = hb::hb_feature_t {
            tag: u32::from_be_bytes(*b"liga"),
            value: 0,
            start: 0,
            end: u32::MAX,
        };
        hb::hb_shape(
            font,
            buffer,
            if letter != 0.0 {
                &feature
            } else {
                std::ptr::null()
            },
            if letter != 0.0 { 1 } else { 0 },
        );
        let mut count = 0;
        let infos = hb::hb_buffer_get_glyph_infos(buffer, &mut count);
        let positions = hb::hb_buffer_get_glyph_positions(buffer, &mut count);
        if count == 0 {
            return vec![];
        }
        let infos = std::slice::from_raw_parts(infos, count as usize);
        let positions = std::slice::from_raw_parts(positions, count as usize);
        infos
            .iter()
            .zip(positions)
            .enumerate()
            .map(|(i, (info, pos))| {
                let last_in_cluster = infos
                    .get(i + 1)
                    .is_none_or(|next| next.cluster != info.cluster);
                let whitespace = text
                    .get(info.cluster as usize..)
                    .and_then(|s| s.chars().next())
                    .is_some_and(|c| c == ' ' || c == '\u{a0}');
                Glyph {
                    glyph: info.codepoint as u16,
                    x: pos.x_offset as f32 / 64.0,
                    y: -(pos.y_offset as f32) / 64.0,
                    advance: pos.x_advance as f32 / 64.0
                        + if last_in_cluster {
                            letter + if whitespace { word } else { 0.0 }
                        } else {
                            0.0
                        },
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shaping_shares_metrics_with_painted_glyphs_and_handles_fallback() {
        let text = "AV e\u{301} שלום 🙂";
        let normal = paragraph(&FontSet::default(), text, "sans-serif", 24.0, 400, 0.0, 0.0);
        let spaced = paragraph(&FontSet::default(), text, "sans-serif", 24.0, 400, 2.0, 3.0);
        assert!(normal.max_intrinsic_width() > 80.0);
        assert!(spaced.max_intrinsic_width() > normal.max_intrinsic_width());
        assert!(normal.height() > 20.0);
        assert!(normal.blob.is_some());
    }
}

#[cfg(test)]
mod private_font_tests {
    use super::*;
    #[test]
    fn synthesize_bold_only_for_a_missing_private_weight() {
        let manager = FontMgr::default();
        let family = generic_family("sans-serif");
        let regular = manager
            .match_family_style(family, FontStyle::normal())
            .unwrap();
        let mut fonts = FontSet::default();
        fonts.insert("Fixture", 400, regular.clone());
        assert!(!fonts.lookup("Fixture", 500).unwrap().embolden);
        assert!(fonts.lookup("Fixture", 600).unwrap().embolden);
        let ink = |fonts: &FontSet, weight| {
            let text = paragraph(fonts, "Meter", "Fixture", 36., weight, 0., 0.);
            let mut surface = skia_safe::surfaces::raster_n32_premul((200, 80)).unwrap();
            surface.canvas().clear(skia_safe::Color::TRANSPARENT);
            text.paint(surface.canvas(), (4., 4.), &Paint::default());
            let pixels = surface.peek_pixels().unwrap();
            let mut coverage = 0u64;
            for y in 0..80 {
                for x in 0..200 {
                    coverage += u64::from(pixels.get_color((x, y)).a());
                }
            }
            (text.width, coverage)
        };
        let normal = ink(&fonts, 400);
        let bold = ink(&fonts, 700);
        assert_eq!(normal.0, bold.0);
        assert!(bold.1 > normal.1);
        // Declared weight takes precedence even for a renamed regular file.
        fonts.insert("Fixture", 700, regular);
        assert_eq!(ink(&fonts, 700), normal);
        let bold_face = manager
            .match_family_style(family, FontStyle::bold())
            .unwrap();
        assert!(bold_face.is_bold());
        fonts.insert("Multiple", 700, bold_face.clone());
        fonts.insert(
            "Multiple",
            500,
            manager
                .match_family_style(family, FontStyle::normal())
                .unwrap(),
        );
        let selected = fonts.lookup("Multiple", 600).unwrap();
        assert_eq!(selected.face.unique_id(), bold_face.unique_id());
        assert!(!selected.embolden);
        assert!(!fonts.lookup("Multiple", 400).unwrap().face.is_bold());
        fonts.insert("AlreadyBold", 400, bold_face);
        assert!(!fonts.lookup("AlreadyBold", 700).unwrap().embolden);
    }

    #[test]
    fn font_alias_does_not_leak_between_documents_or_layout_cache_entries() {
        let measure = |set| {
            paragraph(
                set,
                "iiii WWWW",
                "WebScenePrivateFace, sans-serif",
                30.,
                400,
                0.,
                0.,
            )
            .width
        };
        let empty = FontSet::default();
        let fallback = measure(&empty);
        let mut custom = empty.clone();
        let face = FontMgr::default()
            .match_family_style(generic_family("monospace"), FontStyle::normal())
            .unwrap();
        custom.insert("websceneprivateface", 400, face);
        assert_ne!(measure(&custom), fallback);
        assert_eq!(measure(&empty), fallback);
        assert!(custom.register("Bad", 400, b"invalid font").is_err());
    }
}
