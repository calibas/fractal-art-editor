//! Thumbnails shown smaller than their pictures.
//!
//! egui draws a texture from its one level, bilinearly (egui-wgpu makes no
//! mipmaps), so a picture shown at less than half its size skips pixels
//! and its fine detail sparkles. A thumbnail shown small is uploaded as a
//! copy shrunk to the size it is shown at, with a proper filter, and made
//! again when that size moves a step.

/// The longer side a thumbnail whose picture is `full` pixels on its
/// longer side is uploaded at, to be shown `shown` physical pixels
/// across: the picture itself while it is shown at half its size or more
/// (bilinear holds there), otherwise the shown size rounded up to the next
/// 32 -- a step, so resizing a gallery remakes it now and then rather than
/// every frame.
pub fn upload_side(full: u32, shown: f32) -> u32 {
    if !(shown > 0.0) || shown * 2.0 >= full as f32 {
        return full;
    }
    (((shown / 32.0).ceil() as u32) * 32).clamp(1, full)
}

/// `image` at `side` on its longer side, its shape kept (a triangle
/// filter, which the image crate widens to the reduction), as an egui
/// image. The picture itself when `side` is not smaller.
pub fn shrunk(image: &image::RgbaImage, side: u32) -> egui::ColorImage {
    let (w, h) = image.dimensions();
    let longer = w.max(h);
    let to_egui = |i: &image::RgbaImage| egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw());
    if side >= longer || longer == 0 {
        return to_egui(image);
    }
    let k = side as f64 / longer as f64;
    let side_of = |n: u32| ((n as f64 * k).round() as u32).max(1);
    to_egui(&image::imageops::resize(image, side_of(w), side_of(h), image::imageops::FilterType::Triangle))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Shown at half its size or more, the picture itself; smaller, the
    /// shown size in steps of 32, never past the picture.
    #[test]
    fn a_thumbnail_is_uploaded_at_the_size_it_is_shown() {
        assert_eq!(upload_side(256, 256.0), 256);
        assert_eq!(upload_side(256, 128.0), 256, "half its size: bilinear holds");
        assert_eq!(upload_side(256, 127.0), 128);
        assert_eq!(upload_side(256, 64.0), 64);
        assert_eq!(upload_side(256, 65.0), 96);
        assert_eq!(upload_side(512, 100.0), 128);
        assert_eq!(upload_side(256, 0.0), 256, "a size not yet known");
        let img = image::RgbaImage::from_pixel(200, 100, image::Rgba([10, 20, 30, 255]));
        let small = shrunk(&img, 50);
        assert_eq!(small.size, [50, 25], "its shape kept");
        assert_eq!(shrunk(&img, 400).size, [200, 100], "never enlarged");
    }
}
