use crate::preview::Raster;
use gpui::RenderImage;
use std::sync::Arc;
pub use unity_ui::design::*;

pub fn variant(dark: bool, mode: crate::preferences::ThemeMode) -> Variant {
    match (dark, mode) {
        (false, _) => Variant::Light,
        (true, crate::preferences::ThemeMode::UnityDarkClassic) => Variant::UnityDarkClassic,
        (true, crate::preferences::ThemeMode::AppUiDark) => Variant::AppUiDark,
    }
}
pub fn render_image(mut raster: Raster) -> Arc<RenderImage> {
    // GPUI accepts BGRA frames. The package decoder and Windows icon reader return RGBA.
    for pixel in raster.rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let image =
        image::RgbaImage::from_raw(raster.size[0] as u32, raster.size[1] as u32, raster.rgba)
            .expect("The raster dimensions must match its pixels.");
    Arc::new(RenderImage::new(vec![image::Frame::new(image)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_rgba_to_gpui_bgra_without_changing_alpha() {
        let image = render_image(Raster {
            size: [2, 1],
            rgba: vec![255, 12, 34, 128, 0, 90, 240, 255],
        });
        assert_eq!(
            image.as_bytes(0).unwrap(),
            &[34, 12, 255, 128, 240, 90, 0, 255]
        );
    }
}
