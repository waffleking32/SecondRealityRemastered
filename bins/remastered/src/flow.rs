//! What the player is doing, as a pure state machine (spec `2026-11-29-demo-sequence-design.md`
//! §6.1): playing a run, showing the menu, or quitting, and the keys and events that move
//! between them. The window code turns each [`Command`] into music, effects and redraws.
//!
//! Items are indices into `registry::EFFECTS`, the menu's order (the demo's, then DDSTARS).

use crate::menu::MenuState;

/// The player's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// A run is playing: it started at item `from`, item `on` is on screen. `alone` is a
    /// `--part` run (that part only).
    Playing { from: usize, on: usize, alone: bool },
    /// The menu, with its selection.
    Menu(MenuState),
    /// The player is quitting.
    Quit,
}

/// What the window code has to do after a transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Nothing changes outside the flow.
    Stay,
    /// Stop what plays and play the demo from item `from` on (DDSTARS alone).
    Play { from: usize },
    /// Stop what plays and show the menu (the flow holds its selection).
    ShowMenu,
    /// Exit.
    Quit,
}

impl Flow {
    /// The demo from item `from` on (`--start`, or the demo's beginning).
    pub fn demo(from: usize) -> Flow {
        Flow::Playing {
            from,
            on: from,
            alone: false,
        }
    }

    /// One part only (`--part`).
    pub fn part(item: usize) -> Flow {
        Flow::Playing {
            from: item,
            on: item,
            alone: true,
        }
    }

    fn menu_at(&mut self, selected: usize, len: usize) -> Command {
        let mut state = MenuState::new(len);
        state.selected = selected.min(len.saturating_sub(1));
        *self = Flow::Menu(state);
        Command::ShowMenu
    }

    /// ESC: while playing, the menu with the part on screen selected; in the menu, quit.
    pub fn escape(&mut self, len: usize) -> Command {
        match *self {
            Flow::Playing { on, .. } => self.menu_at(on, len),
            Flow::Menu(_) | Flow::Quit => {
                *self = Flow::Quit;
                Command::Quit
            }
        }
    }

    /// Enter: in the menu, the demo from the selected item on; otherwise nothing.
    pub fn enter(&mut self) -> Command {
        match *self {
            Flow::Menu(state) => {
                *self = Flow::demo(state.selected);
                Command::Play {
                    from: state.selected,
                }
            }
            Flow::Playing { .. } | Flow::Quit => Command::Stay,
        }
    }

    /// The run reached its next part, item `item`.
    pub fn part_changed(&mut self, item: usize) -> Command {
        if let Flow::Playing { on, .. } = self {
            *on = item;
        }
        Command::Stay
    }

    /// The run's last part ended. A demo run shows the menu with the item it started from
    /// selected (Enter plays it again); a `--part` run holds its last frame, as before.
    pub fn ended(&mut self, len: usize) -> Command {
        match *self {
            Flow::Playing {
                from, alone: false, ..
            } => self.menu_at(from, len),
            Flow::Playing { alone: true, .. } | Flow::Menu(_) | Flow::Quit => Command::Stay,
        }
    }

    /// The window was closed.
    pub fn close(&mut self) -> Command {
        *self = Flow::Quit;
        Command::Quit
    }

    /// The menu's state, when it shows (for the arrows).
    pub fn menu_mut(&mut self) -> Option<&mut MenuState> {
        match self {
            Flow::Menu(state) => Some(state),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEN: usize = 20;

    fn menu(selected: usize) -> Flow {
        let mut state = MenuState::new(LEN);
        state.selected = selected;
        Flow::Menu(state)
    }

    #[test]
    fn esc_while_playing_shows_the_menu_on_the_part_that_was_playing() {
        let mut f = Flow::demo(0);
        f.part_changed(1);
        f.part_changed(2);
        assert_eq!(f.escape(LEN), Command::ShowMenu);
        assert_eq!(f, menu(2));
        let mut f = Flow::part(7);
        assert_eq!(f.escape(LEN), Command::ShowMenu);
        assert_eq!(f, menu(7));
    }

    #[test]
    fn esc_twice_quits() {
        let mut f = Flow::demo(0);
        assert_eq!(f.escape(LEN), Command::ShowMenu);
        assert_eq!(f.escape(LEN), Command::Quit);
        assert_eq!(f, Flow::Quit);
        assert_eq!(f.escape(LEN), Command::Quit);
    }

    #[test]
    fn enter_in_the_menu_plays_from_the_selection() {
        let mut f = menu(9);
        assert_eq!(f.enter(), Command::Play { from: 9 });
        assert_eq!(
            f,
            Flow::Playing {
                from: 9,
                on: 9,
                alone: false
            }
        );
        // Enter while playing does nothing.
        assert_eq!(f.enter(), Command::Stay);
        assert_eq!(f, Flow::demo(9));
        // The hidden part is an item like the others (the sequence plays it alone).
        let mut f = menu(LEN - 1);
        assert_eq!(f.enter(), Command::Play { from: LEN - 1 });
    }

    #[test]
    fn parts_change_while_the_run_plays_on() {
        let mut f = Flow::demo(4);
        for item in 5..19 {
            assert_eq!(f.part_changed(item), Command::Stay);
            assert_eq!(
                f,
                Flow::Playing {
                    from: 4,
                    on: item,
                    alone: false
                }
            );
        }
        // Outside a run it is ignored.
        let mut f = menu(3);
        assert_eq!(f.part_changed(5), Command::Stay);
        assert_eq!(f, menu(3));
    }

    #[test]
    fn the_end_of_the_demo_shows_the_menu_on_where_the_run_started() {
        let mut f = Flow::demo(0);
        f.part_changed(18);
        assert_eq!(f.ended(LEN), Command::ShowMenu);
        assert_eq!(f, menu(0));
        let mut f = Flow::demo(LEN - 1);
        assert_eq!(f.ended(LEN), Command::ShowMenu);
        assert_eq!(f, menu(LEN - 1));
        // Then Enter plays the same run again, and ESC quits.
        assert_eq!(f.enter(), Command::Play { from: LEN - 1 });
        let mut f = menu(0);
        assert_eq!(f.escape(LEN), Command::Quit);
    }

    #[test]
    fn the_end_of_a_single_part_holds_it() {
        let mut f = Flow::part(3);
        assert_eq!(f.ended(LEN), Command::Stay);
        assert_eq!(f, Flow::part(3));
        let mut f = menu(2);
        assert_eq!(f.ended(LEN), Command::Stay);
        assert_eq!(f, menu(2));
    }

    #[test]
    fn closing_quits_from_anywhere_and_the_menu_is_only_there_in_the_menu() {
        for mut f in [Flow::demo(0), Flow::part(1), menu(4)] {
            assert_eq!(f.close(), Command::Quit);
            assert_eq!(f, Flow::Quit);
        }
        assert!(Flow::demo(0).menu_mut().is_none());
        assert_eq!(menu(4).menu_mut().map(|m| m.selected), Some(4));
        // A selection past the end (never from the registry) is clamped.
        let mut f = Flow::Playing {
            from: 0,
            on: 99,
            alone: false,
        };
        f.escape(LEN);
        assert_eq!(f, menu(LEN - 1));
    }
}
