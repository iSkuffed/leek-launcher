//! Where the focus is: on the page, or in the sidebar. The decisions are plain
//! functions of a `Nav`, so keyboard and pad share them and they are testable.

use super::{PAGES, Page, pad::Nav};
use crate::style::Control;
use launcher::runtime::Runtime;

/// What the sidebar offers: the pages, then the runtimes that can be chosen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Item {
    Page(Page),
    Runtime(Runtime),
}

pub fn items() -> Vec<Item> {
    let pages = PAGES.iter().map(|p| Item::Page(p.0));
    let runtimes = Runtime::ALL.into_iter().map(Item::Runtime);
    pages.chain(runtimes).collect()
}

/// What a press does while the sidebar has the focus.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Move {
    /// Focus another entry.
    To(usize),
    /// Choose the focused entry.
    Choose,
    /// Back into the page.
    Page,
    Nothing,
}

/// `at` is the focused entry of `len`.
pub fn in_sidebar(at: usize, len: usize, nav: Nav) -> Move {
    match nav {
        Nav::Up => Move::To((at + len - 1) % len),
        Nav::Down => Move::To((at + 1) % len),
        Nav::Right => Move::Page,
        Nav::Select => Move::Choose,
        _ => Move::Nothing,
    }
}

/// Whether a press on the page moves the focus to the sidebar: Back always,
/// and Left from what has nothing further left to change (`None`: the Play
/// page, which has no rows).
pub fn leaves_page(nav: Nav, control: Option<&Control>) -> bool {
    match nav {
        Nav::Back => true,
        Nav::Left => match control {
            None | Some(
                Control::Button { .. }
                | Control::Pin { .. }
                | Control::Greyed { .. }
                | Control::Info(_)
                | Control::Keys { .. },
            ) => true,
            Some(Control::Slider { index, .. }) => *index == Some(0),
            Some(Control::Pick(_)) => false,
        },
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Windows has LARP only
    #[cfg(unix)]
    #[test]
    fn the_sidebar_lists_pages_then_choosable_runtimes() {
        let items = items();
        assert_eq!(items.len(), PAGES.len() + 2);
        assert_eq!(items[0], Item::Page(Page::Play));
        assert_eq!(items[PAGES.len()], Item::Runtime(Runtime::Larp));
        assert_eq!(items[PAGES.len() + 1], Item::Runtime(Runtime::Vodka));
    }

    #[test]
    fn up_and_down_wrap_and_right_returns() {
        assert_eq!(in_sidebar(0, 5, Nav::Down), Move::To(1));
        assert_eq!(in_sidebar(4, 5, Nav::Down), Move::To(0));
        assert_eq!(in_sidebar(0, 5, Nav::Up), Move::To(4));
        assert_eq!(in_sidebar(2, 5, Nav::Right), Move::Page);
        assert_eq!(in_sidebar(2, 5, Nav::Select), Move::Choose);
        // B and Left do nothing in the sidebar
        for nav in [Nav::Back, Nav::Left, Nav::TabNext] {
            assert_eq!(in_sidebar(2, 5, nav), Move::Nothing);
        }
    }

    #[test]
    fn left_leaves_the_page_only_from_the_leftmost_value() {
        let slider = |index| Control::Slider {
            index,
            len: 6,
            zero: None,
            text: String::new(),
        };
        assert!(leaves_page(Nav::Left, None));
        assert!(leaves_page(Nav::Left, Some(&Control::Info(String::new()))));
        assert!(leaves_page(Nav::Left, Some(&slider(Some(0)))));
        assert!(!leaves_page(Nav::Left, Some(&slider(Some(2)))));
        assert!(!leaves_page(Nav::Left, Some(&slider(None))));
        assert!(!leaves_page(Nav::Left, Some(&Control::Pick(String::new()))));
        // B always does, Right and A never
        assert!(leaves_page(Nav::Back, Some(&Control::Pick(String::new()))));
        assert!(!leaves_page(Nav::Right, None));
        assert!(!leaves_page(Nav::Select, None));
    }
}
