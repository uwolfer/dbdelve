//! The list of values a column takes, offered under an input that edits one.
//!
//! The input stays the value: the list only helps fill it in. Enter picks the
//! highlighted entry, and with nothing highlighted the typed text is what is
//! written, so a value the list does not know still goes to the server, which
//! decides. One list behind the grid's cell, the row panel and the New row
//! form, so the three cannot disagree about what is offered or what Enter
//! takes.

use std::rc::Rc;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    fuzzy::{Fuzzy, Query},
    theme::{Theme, layout},
    ui::raised_card,
};

/// The narrowest the list is drawn, so a short value under a narrow input
/// still has a list wide enough to read and click.
pub const MIN_WIDTH: f32 = 160.;

/// The most entries shown before the list scrolls.
const VISIBLE: f32 = 8.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Value(SharedString),
    Null,
    Default,
}

impl Choice {
    pub fn label(&self) -> SharedString {
        match self {
            Choice::Value(value) => value.clone(),
            Choice::Null => "NULL".into(),
            Choice::Default => "DEFAULT".into(),
        }
    }
}

#[derive(Clone)]
pub struct Choices {
    entries: Vec<Choice>,
    /// What the input opened with. While it still holds that, nothing has been
    /// typed, and the whole list is shown rather than the entries matching
    /// the current value, which would be that value alone.
    seed: SharedString,
    /// The text the shown entries were narrowed by, so a change to it is seen
    /// and the highlight moves to the best match.
    narrowed_by: SharedString,
    /// Shown entries, by index into `entries`, best match first.
    shown: Vec<usize>,
    /// An index into `entries`, and only ever one of `shown`.
    highlight: Option<usize>,
}

impl Choices {
    /// `None` for a column with no values to offer. `NULL` and `DEFAULT` come
    /// last and only where the column takes them; the highlight starts on the
    /// value the input opened with.
    pub fn new(
        values: &[SharedString],
        null: bool,
        default: bool,
        seed: SharedString,
    ) -> Option<Self> {
        if values.is_empty() {
            return None;
        }
        let entries: Vec<Choice> = values
            .iter()
            .cloned()
            .map(Choice::Value)
            .chain(null.then_some(Choice::Null))
            .chain(default.then_some(Choice::Default))
            .collect();
        let highlight = entries
            .iter()
            .position(|entry| *entry == Choice::Value(seed.clone()));
        Some(Self {
            shown: (0..entries.len()).collect(),
            entries,
            narrowed_by: seed.clone(),
            seed,
            highlight,
        })
    }

    /// Narrow to `text`, what the input holds now. A change of text moves the
    /// highlight to the best match, or off the list when nothing matches.
    /// `false` when the list was already narrowed to `text`.
    pub fn narrow(&mut self, text: &str) -> bool {
        if *self.narrowed_by == *text {
            return false;
        }
        self.narrowed_by = SharedString::from(text.to_string());
        self.shown = if *self.seed == *text {
            (0..self.entries.len()).collect()
        } else {
            let query = Query::new(text);
            let labels: Vec<_> = self.entries.iter().map(Choice::label).collect();
            Fuzzy::new()
                .rank(
                    &query,
                    labels.iter().enumerate(),
                    |(_, label)| label.as_ref(),
                    |_| &[],
                )
                .into_iter()
                .map(|((i, _), _)| i)
                .collect()
        };
        self.highlight = self.shown.first().copied();
        true
    }

    /// The entries to draw, in order, each with whether it is highlighted.
    pub fn shown(&self) -> impl Iterator<Item = (&Choice, bool)> {
        self.shown
            .iter()
            .map(|&i| (&self.entries[i], self.highlight == Some(i)))
    }

    pub fn is_shown(&self) -> bool {
        !self.shown.is_empty()
    }

    /// Move the highlight `by` entries along what is shown, stopping at
    /// either end. With nothing highlighted, down starts at the top and up at
    /// the bottom.
    pub fn step(&mut self, by: isize) {
        let Some(last) = self.shown.len().checked_sub(1) else {
            return;
        };
        let at = self
            .highlight
            .and_then(|highlight| self.shown.iter().position(|&i| i == highlight));
        let to = match at {
            Some(at) => at.saturating_add_signed(by).min(last),
            None if by < 0 => last,
            None => 0,
        };
        self.highlight = Some(self.shown[to]);
    }

    /// Highlight the `nth` entry shown, for a click on it.
    pub fn highlight(&mut self, nth: usize) {
        if let Some(&i) = self.shown.get(nth) {
            self.highlight = Some(i);
        }
    }

    /// What Enter writes: the highlighted entry, or `None` for the typed text.
    pub fn picked(&self) -> Option<&Choice> {
        self.highlight.map(|i| &self.entries[i])
    }
}

/// The list as a card floating under the input it serves, which the caller
/// places at the input's bottom edge. `on_pick` gets the position of the
/// clicked entry among those shown. Drawn on mouse down, before the input's
/// blur would close what it was opened from.
pub fn list(
    choices: &Choices,
    width: gpui::Pixels,
    text_size: f32,
    t: &Theme,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let on_pick = Rc::new(on_pick);
    let row_height = text_size * 1.9;
    let rows = choices
        .shown()
        .enumerate()
        .map(|(nth, (choice, highlighted))| {
            let on_pick = on_pick.clone();
            let keyword = !matches!(choice, Choice::Value(_));
            div()
                .id(nth)
                .h(px(row_height))
                .flex_shrink_0()
                .flex()
                .items_center()
                .px(px(layout::SPACE_SM))
                .rounded(px(layout::RADIUS_CONTROL))
                .whitespace_nowrap()
                .overflow_hidden()
                .text_color(if keyword { t.text_muted } else { t.text })
                .when(keyword, |row| row.italic())
                .when(highlighted, |row| row.bg(t.selection))
                .when(!highlighted, |row| row.hover(|row| row.bg(t.element_hover)))
                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    window.prevent_default();
                    on_pick(&nth, window, cx);
                })
                .child(choice.label())
        });
    div()
        .child(gpui::deferred(
            gpui::anchored()
                .snap_to_window_with_margin(px(layout::SPACE_SM))
                .child(raised_card(
                    div()
                        .id("choices")
                        .min_w(width)
                        .max_h(px(row_height * VISIBLE + layout::SPACE_XS * 2.))
                        .overflow_y_scroll()
                        .p(px(layout::SPACE_XS))
                        .flex()
                        .flex_col()
                        .rounded(px(layout::RADIUS_CONTROL))
                        .text_size(px(text_size))
                        .children(rows),
                    *t,
                )),
        ))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn moods(seed: &str) -> Choices {
        let values = ["sad", "ok", "happy"].map(SharedString::from);
        Choices::new(&values, true, false, seed.into()).unwrap()
    }

    fn labels(choices: &Choices) -> Vec<SharedString> {
        choices.shown().map(|(choice, _)| choice.label()).collect()
    }

    #[test]
    fn the_whole_list_shows_until_typed_into_and_then_narrows_to_the_best_match() {
        let mut choices = moods("ok");
        choices.narrow("ok");
        assert_eq!(labels(&choices), ["sad", "ok", "happy", "NULL"]);
        assert_eq!(choices.picked(), Some(&Choice::Value("ok".into())));

        choices.narrow("ha");
        assert_eq!(labels(&choices), ["happy"]);
        assert_eq!(choices.picked(), Some(&Choice::Value("happy".into())));

        choices.narrow("nu");
        assert_eq!(choices.picked(), Some(&Choice::Null));
    }

    #[test]
    fn typed_text_nothing_matches_is_what_enter_writes() {
        let mut choices = moods("ok");
        choices.narrow("zzz");
        assert!(!choices.is_shown());
        assert_eq!(choices.picked(), None);
    }

    #[test]
    fn the_highlight_steps_within_the_list_and_starts_at_an_end_from_nowhere() {
        let mut choices = moods("");
        assert_eq!(choices.picked(), None);
        choices.step(1);
        assert_eq!(choices.picked(), Some(&Choice::Value("sad".into())));
        choices.step(-1);
        assert_eq!(choices.picked(), Some(&Choice::Value("sad".into())));
        choices.step(10);
        assert_eq!(choices.picked(), Some(&Choice::Null));

        let mut choices = moods("");
        choices.step(-1);
        assert_eq!(choices.picked(), Some(&Choice::Null));
    }

    #[test]
    fn a_column_with_no_values_offers_no_list() {
        assert!(Choices::new(&[], true, true, "".into()).is_none());
    }
}
