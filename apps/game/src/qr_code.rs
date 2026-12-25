use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use qrcodegen::{QrCode, QrCodeEcc};

/// The light border a camera needs around the code, in modules.
const BORDER: i32 = 4;

/// One pixel per module. None when the text is too long for a code.
pub(crate) fn qr_code(text: &str) -> Option<Image> {
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).ok()?;
    let side = code.size() + 2 * BORDER;
    let pixels = (0..side * side).map(|i| {
        let dark = code.get_module(i % side - BORDER, i / side - BORDER);
        if dark { 0 } else { 255 }
    });
    let size = Extent3d {
        width: side as u32,
        height: side as u32,
        depth_or_array_layers: 1,
    };
    let mut image = Image::new(
        size,
        TextureDimension::D2,
        pixels.flat_map(|grey| [grey, grey, grey, 255]).collect(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_picture_is_the_code_inside_a_light_border() {
        let text = "https://karts.example/#00";
        let (Some(image), Ok(code)) = (qr_code(text), QrCode::encode_text(text, QrCodeEcc::Medium))
        else {
            panic!("a short text has a code");
        };
        let side = image.width() as i32;
        assert_eq!(side, code.size() + 8);
        let pixels = image.data.unwrap_or_default();
        assert_eq!(pixels.len() as i32, side * side * 4);
        for (i, pixel) in (0..).zip(pixels.chunks(4)) {
            // Outside the code, a module is light.
            let dark = code.get_module(i % side - 4, i / side - 4);
            assert_eq!(pixel, if dark { [0, 0, 0, 255] } else { [255; 4] });
        }
    }

    #[test]
    fn a_text_too_long_has_no_code() {
        assert!(qr_code(&"a".repeat(5000)).is_none());
    }
}
