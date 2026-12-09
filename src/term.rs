//! Which image protocol the terminal speaks. The choice is a pure function of the environment
//! and of what the terminal answered to a query, so it is tested without a terminal.

/// A real graphics protocol. Halfblocks are never used: tables and diagrams are unreadable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Graphics {
    Sixel,
    Kitty,
    Iterm2,
}

/// The variables that hint at a terminal.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Env {
    pub wt_session: bool,
    pub term_program: Option<String>,
    pub kitty_window: bool,
}

impl Env {
    pub fn from_process() -> Self {
        let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
        Env {
            wt_session: set("WT_SESSION"),
            term_program: std::env::var("TERM_PROGRAM").ok().filter(|v| !v.is_empty()),
            kitty_window: set("KITTY_WINDOW_ID"),
        }
    }

    pub fn in_vscode(&self) -> bool {
        self.term_program.as_deref() == Some("vscode")
    }
}

/// What the terminal answered: the protocol it reported, if any, and its cell size in pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Query {
    pub protocol: Option<Graphics>,
    pub cell: Option<(u16, u16)>,
}

/// Cell size when the terminal did not tell.
pub const DEFAULT_CELL: (u16, u16) = (10, 20);

/// The protocol to draw with, or `None` (the figure then opens in the viewer as before).
/// An answer to the query wins; otherwise the environment decides. VS Code draws images only
/// with a setting that is off by default, so there it takes an answer or nothing.
pub fn protocol_choice(env: &Env, query: Option<&Query>) -> Option<Graphics> {
    if let Some(p) = query.and_then(|q| q.protocol) {
        return Some(p);
    }
    if env.in_vscode() {
        return None;
    }
    match env.term_program.as_deref() {
        Some("iTerm.app" | "WezTerm") => return Some(Graphics::Iterm2),
        Some("kitty" | "ghostty") => return Some(Graphics::Kitty),
        _ => {}
    }
    if env.kitty_window {
        return Some(Graphics::Kitty);
    }
    env.wt_session.then_some(Graphics::Sixel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(wt: bool, prog: Option<&str>) -> Env {
        Env { wt_session: wt, term_program: prog.map(Into::into), kitty_window: false }
    }

    fn answer(p: Graphics) -> Query {
        Query { protocol: Some(p), cell: Some((9, 19)) }
    }

    #[test]
    fn windows_terminal_means_sixel_without_an_answer() {
        assert_eq!(protocol_choice(&env(true, None), None), Some(Graphics::Sixel));
        assert_eq!(protocol_choice(&env(true, None), Some(&Query::default())), Some(Graphics::Sixel));
    }

    #[test]
    fn an_answer_beats_the_environment() {
        assert_eq!(protocol_choice(&env(true, None), Some(&answer(Graphics::Kitty))), Some(Graphics::Kitty));
    }

    #[test]
    fn vscode_has_no_images_unless_it_answers() {
        assert_eq!(protocol_choice(&env(false, Some("vscode")), None), None);
        assert_eq!(protocol_choice(&env(true, Some("vscode")), None), None, "WT_SESSION does not leak into VS Code");
        assert_eq!(protocol_choice(&env(false, Some("vscode")), Some(&answer(Graphics::Sixel))), Some(Graphics::Sixel));
    }

    #[test]
    fn known_terminal_programs_map_to_their_protocol() {
        assert_eq!(protocol_choice(&env(false, Some("iTerm.app")), None), Some(Graphics::Iterm2));
        assert_eq!(protocol_choice(&env(false, Some("WezTerm")), None), Some(Graphics::Iterm2));
        assert_eq!(protocol_choice(&env(false, Some("kitty")), None), Some(Graphics::Kitty));
        assert_eq!(protocol_choice(&env(false, Some("ghostty")), None), Some(Graphics::Kitty), "Ghostty speaks the kitty protocol");
        assert_eq!(protocol_choice(&env(false, Some("Apple_Terminal")), None), None);
        assert_eq!(protocol_choice(&env(false, None), None), None);
    }
}
