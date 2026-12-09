//! Figures are decoded, scaled and encoded on a worker thread: the screen never waits for an
//! image. Until a figure is ready its rows stay blank; when it is, the main loop draws again.

use super::rows::{self, Rows};
use image::DynamicImage;
use ratatui::layout::Size;
use ratatui_image::Resize;
use ratatui_image::picker::Picker;
use ratatui_image::sliced::SlicedProtocol;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};

/// A figure at one size: `cols` by `total` cells.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct SizeKey {
    pub path: PathBuf,
    pub cols: u16,
    pub total: u16,
}

/// A figure ready to draw.
pub(super) enum Encoded {
    /// Sixel, one image per cell row (see `rows`).
    Rows(Rows),
    /// Kitty and iTerm2: ratatui-image's sliced protocol.
    Sliced(SlicedProtocol),
}

pub(super) struct Job {
    pub key: SizeKey,
    pub picker: Picker,
    pub cell: (u16, u16),
    pub bg: Option<[u8; 3]>,
    /// Encode as sixel rows.
    pub rows: bool,
}

/// Decoded images the worker keeps (a figure is encoded again at each new size).
const DECODED: usize = 8;

pub(super) struct Encoder {
    jobs: Sender<Job>,
    done: Receiver<(SizeKey, Option<Encoded>)>,
}

impl Encoder {
    pub fn spawn() -> Self {
        let (jobs, rx) = channel::<Job>();
        let (tx, done) = channel();
        std::thread::spawn(move || {
            let mut decoded: HashMap<PathBuf, Option<DynamicImage>> = HashMap::new();
            for job in rx {
                if decoded.len() >= DECODED && !decoded.contains_key(&job.key.path) {
                    decoded.clear();
                }
                let img = decoded.entry(job.key.path.clone()).or_insert_with(|| decode(&job.key.path, job.bg));
                let out = img.as_ref().and_then(|img| encode(&job, img));
                if tx.send((job.key, out)).is_err() {
                    break;
                }
            }
        });
        Encoder { jobs, done }
    }

    pub fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// What is ready now.
    pub fn ready(&self) -> impl Iterator<Item = (SizeKey, Option<Encoded>)> + '_ {
        self.done.try_iter()
    }

    /// Waits for the next result (tests).
    #[cfg(test)]
    pub fn wait(&self) -> Option<(SizeKey, Option<Encoded>)> {
        self.done.recv().ok()
    }
}

fn decode(path: &std::path::Path, bg: Option<[u8; 3]>) -> Option<DynamicImage> {
    let img = image::ImageReader::open(path).ok()?.decode().ok()?;
    Some(match bg {
        Some(bg) => {
            let mut rgba = img.to_rgba8();
            crate::recolor::onto_background(&mut rgba, bg);
            DynamicImage::ImageRgba8(rgba)
        }
        None => crate::recolor::flatten_on_white(img),
    })
}

fn encode(job: &Job, img: &DynamicImage) -> Option<Encoded> {
    let (cols, total) = (job.key.cols, job.key.total);
    if job.rows {
        return rows::encode(img, job.cell, cols, total).map(Encoded::Rows);
    }
    let resize = Resize::Fit(Some(image::imageops::FilterType::CatmullRom));
    SlicedProtocol::new_with_resize(&job.picker, img.clone(), Size::new(cols, total), resize).ok().map(Encoded::Sliced)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_transparent_png_with_black_strokes_is_opaque_white_when_the_background_is_unknown() {
        let path = std::env::temp_dir().join(format!("pp-fig-alpha-{}.png", std::process::id()));
        let mut img = image::RgbaImage::from_pixel(3, 1, image::Rgba([0, 0, 0, 0]));
        img.put_pixel(1, 0, image::Rgba([0, 0, 0, 255]));
        img.save(&path).unwrap();
        let out = decode(&path, None).expect("decodes");
        let _ = std::fs::remove_file(&path);
        assert!(!out.color().has_alpha());
        let px = out.to_rgba8();
        assert_eq!(px.get_pixel(0, 0).0, [255, 255, 255, 255]);
        assert_eq!(px.get_pixel(1, 0).0, [0, 0, 0, 255]);
    }
}
