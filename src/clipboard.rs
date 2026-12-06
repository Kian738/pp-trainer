//! The clipboard behind a trait, so tests use a fake. The real one asks the system (`arboard`)
//! and also writes an OSC 52 sequence, which works over SSH where no system clipboard exists.

use std::io::Write;

pub trait Clipboard {
    /// Puts `text` on the clipboard. True when it (probably) arrived.
    fn copy(&mut self, text: &str) -> bool;
}

/// Does nothing and says so: the default until the shell sets a real one.
pub struct NoClipboard;

impl Clipboard for NoClipboard {
    fn copy(&mut self, _text: &str) -> bool {
        false
    }
}

pub struct SystemClipboard;

impl Clipboard for SystemClipboard {
    /// The system clipboard's answer; OSC 52 is always written too. Over SSH (`SSH_TTY` or
    /// `SSH_CONNECTION` set) the system clipboard is the remote machine's, so there the OSC 52
    /// write counts as success even when `arboard` fails.
    fn copy(&mut self, text: &str) -> bool {
        let system = arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_string())).is_ok();
        let mut out = std::io::stdout();
        let wrote = out.write_all(osc52(text).as_bytes()).and_then(|()| out.flush()).is_ok();
        system || (wrote && over_ssh())
    }
}

fn over_ssh() -> bool {
    ["SSH_TTY", "SSH_CONNECTION"].iter().any(|v| std::env::var_os(v).is_some_and(|s| !s.is_empty()))
}

/// `ESC ] 52 ; c ; <base64> BEL`: "set the clipboard".
pub fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

/// Standard base64 with padding.
pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
pub mod fake {
    use super::Clipboard;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// Records what was copied; `ok` is the answer it gives.
    pub struct Fake {
        pub texts: Rc<RefCell<Vec<String>>>,
        pub ok: bool,
    }

    impl Fake {
        pub fn new(ok: bool) -> (Self, Rc<RefCell<Vec<String>>>) {
            let texts = Rc::new(RefCell::new(Vec::new()));
            (Fake { texts: texts.clone(), ok }, texts)
        }
    }

    impl Clipboard for Fake {
        fn copy(&mut self, text: &str) -> bool {
            self.texts.borrow_mut().push(text.to_string());
            self.ok
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_the_rfc_4648_vectors() {
        for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("fooba", "Zm9vYmE="), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(plain.as_bytes()), coded, "{plain:?}");
        }
        assert_eq!(base64(&[0xff, 0xfe, 0xfd]), "//79");
        assert_eq!(base64("ä".as_bytes()), "w6Q=", "utf-8 bytes");
    }

    #[test]
    fn osc52_wraps_the_base64() {
        assert_eq!(osc52("foo"), "\x1b]52;c;Zm9v\x07");
    }

    #[test]
    fn the_default_clipboard_reports_failure() {
        assert!(!NoClipboard.copy("x"));
    }
}
