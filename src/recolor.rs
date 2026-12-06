//! Figures are black ink on white paper. On a terminal with another background the paper is
//! replaced by that background, so the figure sits on the screen instead of in a white box.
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

/// Puts the figure onto the terminal background `bg`. Transparent pixels count as white paper
/// first. The result is fully opaque.
pub fn onto_background(img: &mut RgbaImage, bg: [u8; 3]) {
    let light = is_light(bg);
    for p in img.pixels_mut() {
        let a = u32::from(p.0[3]);
        let paper = |c: u8| ((u32::from(c) * a + 255 * (255 - a)) / 255) as u8;
        let rgb = map([paper(p.0[0]), paper(p.0[1]), paper(p.0[2])], bg, light);
        p.0 = [rgb[0], rgb[1], rgb[2], 255];
    }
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
    fn white_paper_becomes_the_background() {
        assert_eq!(one([255, 255, 255, 255], LIGHT), [250, 244, 230, 255]);
        assert_eq!(one([255, 255, 255, 255], DARK), [30, 32, 40, 255]);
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
        assert_eq!(one([10, 200, 10, 0], DARK), [30, 32, 40, 255]);
    }

    #[test]
    fn size_and_opacity_are_kept() {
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
