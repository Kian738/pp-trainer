//! Sixel figures as one image per cell row.
//!
//! A figure sent as one block costs its whole size on every frame it moves (Windows Terminal
//! reads sixel at about 1.3 MB/s, so a 250 KB figure took 190 ms per scroll step). Cut into
//! rows, each row is its own small image whose text never depends on where the figure is on
//! screen. When the terminal shifts the screen itself (see `scroll_region`), the rows already
//! there move with it and the buffer diff sends only the rows that came into view.

use image::DynamicImage;
use image::imageops::FilterType;
use ratatui::buffer::{Buffer, CellDiffOption};
use ratatui::layout::{Rect, Size};
use ratatui_image::{FontSize, Resize};
use std::num::NonZeroU16;

/// One figure at one size: a complete sixel sequence per cell row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rows {
    /// Width in cells.
    pub cols: u16,
    pub rows: Vec<String>,
}

/// The figure scaled to fit `cols` by `total` cells (smooth filter, shape kept), cut into rows
/// of `cell.1` pixels and encoded. `None` when it cannot be encoded.
pub fn encode(img: &DynamicImage, cell: (u16, u16), cols: u16, total: u16) -> Option<Rows> {
    let font = FontSize::new(cell.0.max(1), cell.1.max(1));
    let resize = Resize::Fit(Some(FilterType::CatmullRom));
    let size = resize.size_for(img, font, Size::new(cols, total));
    let scaled = resize.resize(img, font, size, None).to_rgba8();
    let (w, h) = (scaled.width() as usize, scaled.height() as usize);
    let fh = usize::from(font.height);
    let raw = scaled.as_raw();
    let mut rows = Vec::with_capacity(usize::from(size.height));
    for r in 0..usize::from(size.height) {
        let lo = r * fh;
        if lo >= h {
            break;
        }
        let hi = (lo + fh).min(h);
        let strip = &raw[lo * w * 4..hi * w * 4];
        let six = icy_sixel::sixel_encode(strip, w, hi - lo, &icy_sixel::EncodeOptions::default()).ok()?;
        // Erase the row's cells first: text under the figure must not show through its
        // transparent parts.
        rows.push(format!("\x1b[{}X{six}", size.width));
    }
    Some(Rows { cols: size.width, rows })
}

/// Draws rows `first..first + area.height` into `area`: each row's image sits in the row's
/// first cell (one column wide to the diff), the rest of the row is left to it.
pub fn render(rows: &Rows, area: Rect, first: u16, buf: &mut Buffer) {
    let width = rows.cols.min(area.width);
    let unit = CellDiffOption::ForcedWidth(NonZeroU16::MIN);
    for k in 0..area.height {
        let Some(data) = rows.rows.get(usize::from(first + k)) else { break };
        let y = area.y + k;
        if let Some(cell) = buf.cell_mut((area.x, y)) {
            cell.set_symbol(data).set_diff_option(unit);
        }
        for x in area.x + 1..area.x + width {
            if let Some(cell) = buf.cell_mut((x, y)) {
                cell.set_diff_option(CellDiffOption::Skip);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn figure(w: u32, h: u32) -> DynamicImage {
        DynamicImage::ImageRgba8(image::RgbaImage::from_fn(w, h, |x, y| image::Rgba([(x * 7) as u8, (y * 3) as u8, 90, 255])))
    }

    #[test]
    fn a_figure_is_one_image_per_row_each_one_row_high() {
        // 80x100 px in 10x20 cells: 8 columns, 5 rows.
        let r = encode(&figure(80, 100), (10, 20), 8, 5).unwrap();
        assert_eq!((r.cols, r.rows.len()), (8, 5));
        for row in &r.rows {
            assert!(row.starts_with("\x1b[8X\x1bP"), "{:?}", &row[..12]);
            // The raster size says one row of 20 px.
            assert!(row.contains("\"1;1;80;20"), "{:?}", &row[..30]);
            assert!(row.ends_with("\x1b\\"));
        }
    }

    #[test]
    fn a_row_is_drawn_the_same_wherever_it_is_on_screen() {
        let r = encode(&figure(40, 60), (10, 20), 4, 3).unwrap();
        let mut a = Buffer::empty(Rect::new(0, 0, 10, 6));
        let mut b = Buffer::empty(Rect::new(0, 0, 10, 6));
        // Rows 1..3 at the top of `a`, rows 0..3 one row lower in `b`.
        render(&r, Rect::new(2, 0, 4, 2), 1, &mut a);
        render(&r, Rect::new(2, 1, 4, 3), 0, &mut b);
        assert_eq!(a[(2, 0)].symbol(), r.rows[1]);
        assert_eq!(a[(2, 0)], b[(2, 2)]);
        assert_eq!(a[(2, 1)], b[(2, 3)]);
        assert_eq!(a[(3, 0)].diff_option, CellDiffOption::Skip);
    }

    #[test]
    fn rows_past_the_figure_are_left_alone() {
        let r = encode(&figure(40, 40), (10, 20), 4, 2).unwrap();
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 4));
        render(&r, Rect::new(0, 0, 4, 4), 1, &mut buf);
        assert_eq!(buf[(0, 0)].symbol(), r.rows[1]);
        assert_eq!(buf[(0, 1)].symbol(), " ");
    }
}
