use webscene::{ResourceLoader, ResourceRequest, ResourceResponse};
pub struct Document(pub Vec<u8>);
pub const URL: &str = "https://fixture.invalid/index.html";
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

// Match the live stream format in captures so Skia uses the same blending path.
pub fn surface(size: (i32, i32)) -> Option<skia_safe::Surface> {
    use skia_safe::{surfaces, AlphaType, ColorType, ImageInfo};
    let info = ImageInfo::new(size, ColorType::RGBA8888, AlphaType::Premul, None);
    surfaces::raster(&info, None, None)
}
