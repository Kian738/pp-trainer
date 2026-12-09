//! Figures are black ink on white paper. On a terminal with another background the paper is
//! replaced by that background and made transparent, so the figure sits on the screen (also
//! a translucent one) instead of in a box.
//! Pure pixel maths; the geometry never changes.

use image::RgbaImage;

/// Perceived brightness above which a background counts as light.
const LIGHT_LUMA: u32 = 128;

/// Whether `bg` is a light colour (Rec. 601 luma over 128).
pub fn is_light(bg: [u8; 3]) -> bool {
    (299 * u32::from(bg[0]) + 587 * u32::from(bg[1]) + 114 * u32::from(bg[2])) / 1000 > LIGHT_LUMA
}

/// One pixel onto `bg`. `px` is opaque RGB (transparency is already composited as paper).
fn map(px: [u8; 3], bg: [u8; 3], light: bool) -> [u8; 3] {
    let mut out = [0u8; 3];
    if light {
        // Multiply: white becomes the background, black stays black, colours stay colours.
        for i in 0..3 {
            out[i] = (u32::from(px[i]) * u32::from(bg[i]) / 255) as u8;
        }
    } else {
        // Lightness inversion that keeps the hue (c + (255 - max - min)), then screen onto the
        // background: white paper becomes the background, black ink becomes white.
        let max = u32::from(*px.iter().max().unwrap_or(&0));
        let min = u32::from(*px.iter().min().unwrap_or(&0));
        for i in 0..3 {
            let c = u32::from(px[i]) + 255 - max - min;
            out[i] = (u32::from(bg[i]) + c * (255 - u32::from(bg[i])) / 255).min(255) as u8;
        }
    }
    out
}

/// Ink below which a pixel counts as paper (scan and anti-aliasing noise on white).
const PAPER: u32 = 4;
/// Ink at which a pixel is fully opaque; lighter pixels fade out (the anti-aliased edge).
const FADE: u32 = 48;

/// Puts the figure onto the terminal background `bg`. Transparent pixels count as white paper
/// first. The paper itself becomes transparent, so a translucent terminal shows through it;
/// ink is opaque and drawn as it looks on `bg` (the edges fade in, so a terminal with alpha
/// blends them and Sixel's on/off transparency keeps the darker half).
pub fn onto_background(img: &mut RgbaImage, bg: [u8; 3]) {
    let light = is_light(bg);
    for p in img.pixels_mut() {
        let a = u32::from(p.0[3]);
        let paper = |c: u8| ((u32::from(c) * a + 255 * (255 - a)) / 255) as u8;
        let px = [paper(p.0[0]), paper(p.0[1]), paper(p.0[2])];
        let ink = 255 - u32::from(*px.iter().min().unwrap_or(&255));
        let alpha = if ink <= PAPER { 0 } else { (ink * 255 / FADE).min(255) as u8 };
        let rgb = map(px, bg, light);
        p.0 = [rgb[0], rgb[1], rgb[2], alpha];
    }
}

/// An image with any transparency composited onto opaque white paper. Used when the terminal's
/// background is unknown: a transparent PNG with black strokes would otherwise be black on a
/// dark terminal (or lose its pixels in a protocol that ignores alpha) and not show at all.
pub fn flatten_on_white(img: image::DynamicImage) -> image::DynamicImage {
    if !img.color().has_alpha() {
        return img;
    }
    let mut rgba = img.to_rgba8();
    for p in rgba.pixels_mut() {
        let a = u32::from(p.0[3]);
        for c in &mut p.0[..3] {
            *c = ((u32::from(*c) * a + 255 * (255 - a)) / 255) as u8;
        }
        p.0[3] = 255;
    }
    image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(rgba).to_rgb8())
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    fn one(px: [u8; 4], bg: [u8; 3]) -> [u8; 4] {
        let mut img = RgbaImage::from_pixel(1, 1, Rgba(px));
        onto_background(&mut img, bg);
        img.get_pixel(0, 0).0
    }

    const LIGHT: [u8; 3] = [250, 244, 230];
    const DARK: [u8; 3] = [30, 32, 40];

    #[test]
    fn a_transparent_png_with_black_strokes_comes_out_opaque_on_white() {
        let mut img = RgbaImage::from_pixel(2, 1, Rgba([0, 0, 0, 0]));
        img.put_pixel(1, 0, Rgba([0, 0, 0, 255]));
        let out = flatten_on_white(image::DynamicImage::ImageRgba8(img));
        assert!(!out.color().has_alpha(), "opaque");
        let rgba = out.to_rgba8();
        assert_eq!(rgba.get_pixel(0, 0).0, [255, 255, 255, 255], "transparent is white paper");
        assert_eq!(rgba.get_pixel(1, 0).0, [0, 0, 0, 255], "the stroke stays black");
    }

    #[test]
    fn half_transparent_ink_blends_with_white() {
        let img = RgbaImage::from_pixel(1, 1, Rgba([0, 0, 0, 128]));
        let px = flatten_on_white(image::DynamicImage::ImageRgba8(img)).to_rgba8().get_pixel(0, 0).0;
        assert!((126..=128).contains(&px[0]) && px[3] == 255, "{px:?}");
    }

    #[test]
    fn white_paper_becomes_the_background() {
        // The paper is transparent (a translucent terminal shows through); its colour is the
        // background's, so a protocol that ignores alpha still draws it right.
        assert_eq!(one([255, 255, 255, 255], LIGHT), [250, 244, 230, 0]);
        assert_eq!(one([255, 255, 255, 255], DARK), [30, 32, 40, 0]);
        assert_eq!(one([0, 0, 0, 0], DARK), [30, 32, 40, 0], "transparent counts as paper");
    }

    #[test]
    fn ink_stays_dark_on_light_and_turns_white_on_dark() {
        assert_eq!(one([0, 0, 0, 255], LIGHT), [0, 0, 0, 255]);
        assert_eq!(one([0, 0, 0, 255], DARK), [255, 255, 255, 255]);
    }

    #[test]
    fn colours_keep_their_hue() {
        for bg in [LIGHT, DARK] {
            let [r, g, b, _] = one([220, 30, 20, 255], bg);
            assert!(r > g && r > b, "{bg:?}: {r} {g} {b}");
            let [r, g, b, _] = one([20, 40, 200, 255], bg);
            assert!(b > r && b > g, "{bg:?}: {r} {g} {b}");
        }
    }

    #[test]
    fn transparency_is_paper() {
        assert_eq!(one([0, 0, 0, 0], LIGHT), one([255, 255, 255, 255], LIGHT));
        assert_eq!(one([10, 200, 10, 0], DARK), [30, 32, 40, 0]);
    }

    #[test]
    fn light_edges_fade_in_and_ink_is_opaque() {
        let a = |v: u8| one([v, v, v, 255], DARK)[3];
        assert_eq!(a(253), 0, "paper noise");
        assert!(a(235) > 0 && a(235) < 128, "a faint edge is mostly see-through");
        assert_eq!(a(180), 255);
        assert_eq!(one([200, 225, 255, 255], LIGHT)[3], 255, "a light fill (a coloured box) stays");
    }

    #[test]
    fn size_is_kept_and_grey_ink_is_opaque() {
        let mut img = RgbaImage::from_pixel(3, 2, Rgba([120, 120, 120, 128]));
        onto_background(&mut img, DARK);
        assert_eq!(img.dimensions(), (3, 2));
        assert!(img.pixels().all(|p| p.0[3] == 255));
        let mut one = RgbaImage::from_pixel(1, 1, Rgba([1, 2, 3, 255]));
        onto_background(&mut one, LIGHT);
        let first = one.clone();
        assert_eq!(one.dimensions(), first.dimensions());
    }

    #[test]
    fn light_and_dark_are_told_apart() {
        assert!(is_light([255, 255, 255]) && is_light(LIGHT));
        assert!(!is_light([0, 0, 0]) && !is_light(DARK));
    }
}
