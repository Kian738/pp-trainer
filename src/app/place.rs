//! "Wo war ich": each example opens where he left it (task scroll, code scroll, a begun
//! prediction), also after a restart.

use super::{App, Phase};
use crate::state::Place;

impl App {
    /// Keeps where he is in the example on screen; nothing before the first one is shown.
    pub(super) fn remember_place(&mut self) {
        let Some(name) = self.on_screen.take() else { return };
        let input = if self.phase == Phase::Predict { self.input.text.clone() } else { String::new() };
        let place = Place { task_off: self.task_off, scroll: self.scroll, input };
        if place == Place::default() {
            self.state.places.remove(&name);
        } else {
            self.state.places.insert(name, place);
        }
    }

    /// Opens `name` where he left it. A begun prediction comes back with the cursor at its end.
    pub(super) fn restore_place(&mut self, name: &str) {
        self.on_screen = Some(name.to_string());
        let Some(p) = self.state.places.get(name).cloned() else { return };
        self.task_off = p.task_off;
        self.scroll = p.scroll.min(self.code.lines().count().saturating_sub(1));
        if !p.input.is_empty() {
            self.input.cursor = p.input.chars().count();
            self.input.text = p.input;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Key;
    use super::super::tests::{day, rig, rig_with, typed};
    use crate::state::fake::MemStore;

    #[test]
    fn an_example_opens_where_he_left_it_also_after_a_restart() {
        // a user liked idea 4 ("Wo war ich"): back to an example, the same spot, the begun guess.
        let store = MemStore::default();
        let name = {
            let mut r = rig_with(store.clone(), day(1));
            let name = r.app.current().unwrap().name.clone();
            typed(&mut r.app, "b: 2");
            r.app.task_off = Some(3);
            r.app.on_key(Key::PageDown);
            assert!(r.app.input.text.is_empty() && r.app.task_off.is_none(), "the next one starts fresh");
            r.app.on_key(Key::PageUp);
            assert_eq!(r.app.current().unwrap().name, name);
            assert_eq!((r.app.input.text.as_str(), r.app.input.cursor, r.app.task_off), ("b: 2", 4, Some(3)));
            r.app.task_off = Some(5);
            r.app.shutdown();
            name
        };
        let r = rig_with(store, day(1));
        assert_eq!(r.app.current().unwrap().name, name);
        assert_eq!((r.app.input.text.as_str(), r.app.task_off), ("b: 2", Some(5)), "after a restart");
    }

    #[test]
    fn an_untouched_example_keeps_no_place() {
        let mut r = rig();
        r.app.on_key(Key::PageDown);
        r.app.on_key(Key::PageUp);
        assert!(r.app.state.places.is_empty(), "{:?}", r.app.state.places);
    }
}
