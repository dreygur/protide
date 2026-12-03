//! Plain text on the engine in one call per site: every line of it a
//! painted line of its surface, the text recorded with the layouts so a
//! copy reads what was painted and a surface that went stops copying.

use gpui::{
    ClickEvent, Context, Div, InteractiveElement, IntoElement, MouseButton, ParentElement,
    SharedString, Stateful, Styled, div,
};

use super::engine::TextSelection;
use super::host::{SelectionHost, on_press, selection_text};
use super::model::SelectableLines;
use super::text::TextLines;
use crate::components::json_tree::with_copy_menu;
use crate::theme::Colors;

/// Low bits of a surface key that name the site, the rest naming the row.
const SITE_BITS: u32 = 8;

/// The surface key of row `row` of text site `site`, so every row of a
/// list of texts selects apart.
pub(crate) const fn surface_of(site: u8, row: usize) -> usize {
    (row << SITE_BITS) | site as usize
}

/// The site a key from `surface_of` names.
pub(crate) const fn site_of(surface: usize) -> u8 {
    (surface & ((1 << SITE_BITS) - 1)) as u8
}

/// One element per line of `text`, painted as the lines of `surface`.
pub(crate) fn line_rows(
    sel: &TextSelection,
    surface: usize,
    text: &str,
    colors: &Colors,
) -> Vec<Div> {
    let lines = TextLines::new(text);
    (0..lines.line_count())
        .map(|i| {
            let paint = sel.paint(surface, i, colors);
            paint
                .track(div())
                .child(paint.text(lines.line_text(i).into_owned(), 0))
        })
        .collect()
}

/// The selection's text, when it is on `surface`.
pub(crate) fn selected_on<V: SelectionHost>(host: &V, surface: usize) -> Option<String> {
    selection_text(host).filter(|_| host.text_selection().surface() == Some(surface))
}

/// `el` with a right click menu offering Copy for the selection on
/// `surface`; with nothing selected there, no menu opens.
pub(crate) fn copy_menu<V: SelectionHost>(
    el: Stateful<Div>,
    surface: usize,
    cx: &Context<V>,
) -> impl IntoElement + use<V> {
    let weak = cx.weak_entity();
    with_copy_menu(el, move |cx| {
        weak.read_with(cx, |host, _| selected_on(host, surface))
            .ok()
            .flatten()
            .map(|text| vec![("Copy".to_string(), text)])
            .unwrap_or_default()
    })
}

/// Whether a clickable row acts on `event`: a single press that left
/// nothing selected, rather than a drag or a double or triple click.
pub(crate) fn plain_click<V: SelectionHost>(host: &V, event: &ClickEvent) -> bool {
    event.click_count() == 1 && selection_text(host).is_none()
}

/// `text` as surface `surface` of the host, without a menu, for a host
/// that offers Copy in a menu of its own.
pub(crate) fn selectable_text<V: SelectionHost>(
    sel: &TextSelection,
    surface: usize,
    text: impl Into<SharedString>,
    cx: &Context<V>,
) -> Stateful<Div> {
    let text = text.into();
    let theme = crate::theme::current(cx);
    let rows = line_rows(sel, surface, &text, &theme.colors);
    let layouts = sel.layouts.clone();
    div()
        .on_children_prepainted(move |_, _, _| {
            layouts.borrow_mut().record_text(surface, text.clone());
        })
        .id(("selectable", surface))
        .debug_selector(move || format!("selectable-{surface}"))
        .flex()
        .flex_col()
        .cursor_text()
        .on_mouse_down(MouseButton::Left, on_press(surface, cx))
        .children(rows)
}

/// `text` as surface `surface` of the host, its right click menu offering
/// Copy for the selection.
pub(crate) fn selectable<V: SelectionHost, T: Into<SharedString>>(
    sel: &TextSelection,
    surface: usize,
    text: T,
    cx: &Context<V>,
) -> impl IntoElement + use<V, T> {
    copy_menu(selectable_text(sel, surface, text, cx), surface, cx)
}
