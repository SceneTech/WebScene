use webscene::{ResourceLoader, ResourceRequest, ResourceResponse};
pub struct Document(pub Vec<u8>);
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

// These hosts accept complete HTML pages as well as WebScene components.
// Keep the original bytes intact. Let the page opt into asynchronous startup
// by defining the component flag before the load event.
pub fn load_document(engine: &mut webscene::Engine) -> Result<(), webscene::Error> {
    engine.load_url(URL)?;
    engine.execute_script(
        r#"(() => {
        const ready = () => {
            if (typeof globalThis.__webSceneComponentReady === 'undefined')
                globalThis.__webSceneComponentReady = true;
        };
        if (document.readyState === 'complete') ready();
        else window.addEventListener('load', ready, { once: true });
    })()"#,
    )
}

// Match the live stream format in captures so Skia uses the same blending path.
pub fn surface(size: (i32, i32)) -> Option<skia_safe::Surface> {
    use skia_safe::{surfaces, AlphaType, ColorType, ImageInfo};
    let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Premul, None);
    surfaces::raster(&info, None, None)
}

// Discover top-level @font-face blocks only in inline styles. No local() or
// network fetches. Keep the source intact for the native parser and scripts.
pub fn document_fonts(html: &str) -> Result<webscene::FontSet, webscene::Error> {
    use cssparser::{Parser, Token};
    use scraper::{Html, Selector};
    let mut fonts = webscene::FontSet::default();
    let document = Html::parse_document(html);
    for style in document.select(&Selector::parse("style").unwrap()) {
        let css = style.text().collect::<String>();
        let mut parser = Parser::new(&css);
        while let Ok(token) = parser.next() {
            if !matches!(token, Token::AtKeyword(name) if name.eq_ignore_ascii_case("font-face")) {
                continue;
            }
            if !matches!(parser.next(), Ok(Token::CurlyBracketBlock)) {
                continue;
            }
            let face = parser
                .parse_nested_block(|block| Ok::<_, cssparser::ParseError<()>>(read_face(block)));
            if let Ok(Some((family, weight, data))) = face {
                fonts.register(&family, weight, &data)?;
            }
        }
    }
    Ok(fonts)
}

fn read_face(input: &mut cssparser::Parser<'_>) -> Option<(String, i32, Vec<u8>)> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use cssparser::Token;
    let (mut family, mut src, mut weight) = (None, None, 400);
    while !input.is_exhausted() {
        if input.try_parse(|p| p.expect_semicolon()).is_ok() {
            continue;
        }
        let name = input.expect_ident_cloned().ok()?;
        input.expect_colon().ok()?;
        match name.to_ascii_lowercase().as_str() {
            "font-family" => {
                let mut value = input.expect_ident_or_string().ok()?.to_string();
                while let Ok(next) = input.try_parse(|p| p.expect_ident_cloned()) {
                    value.push(' ');
                    value.push_str(&next);
                }
                family = Some(value);
            }
            "font-weight" => {
                weight = match input.next().ok()? {
                    Token::Number {
                        int_value: Some(w), ..
                    } => *w,
                    Token::Ident(id) if id.eq_ignore_ascii_case("bold") => 700,
                    Token::Ident(id) if id.eq_ignore_ascii_case("normal") => 400,
                    _ => return None,
                }
            }
            "font-style" if input.expect_ident_matching("normal").is_err() => return None,
            "src" => {
                while !input.is_exhausted() {
                    if let Ok(url) = input.try_parse(|p| p.expect_url()) {
                        if let Some((header, data)) = url.split_once(',') {
                            let header = header.to_ascii_lowercase();
                            if header.starts_with("data:font/") && header.ends_with(";base64") {
                                src = STANDARD.decode(data).ok();
                                break;
                            }
                        }
                    } else if matches!(input.next(), Ok(Token::Semicolon) | Err(_)) {
                        return None;
                    }
                }
            }
            _ => {}
        }
        while let Ok(token) = input.next() {
            if matches!(token, Token::Semicolon) {
                break;
            }
        }
    }
    Some((family?, weight, src?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn embedded_faces_accept_quoted_urls_and_never_fetch_external_sources() {
        let css = r#"src:local("Fallback"),url("data:font/woff2;base64,YWJj") format('woff2'); font-weight:bold; font-family:Sample Mono"#;
        assert_eq!(
            read_face(&mut cssparser::Parser::new(css)),
            Some(("Sample Mono".into(), 700, b"abc".to_vec()))
        );
        let html = r#"<script>const text = '@font-face{font-family:a;src:url(data:font/woff2;base64,YWJj)}'</script><style>@font-face{font-family:a;src:url(https://example.invalid/font)}</style>"#;
        assert!(document_fonts(html).is_ok());
        let invalid = format!("<style>@font-face{{{css}}}</style>");
        assert!(document_fonts(&invalid).is_err());
    }
}
