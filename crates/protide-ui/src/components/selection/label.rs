//! Plain text on the engine in one call per site: every line of it a
//! painted line of its surface, the text recorded with the layouts so a
//! copy reads what was painted and a surface that went stops copying.

use std::ops::Range;

use gpui::{
    App, ClickEvent, Context, Div, HighlightStyle, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, Stateful, Styled, div,
};
use gpui_component::Rope;
use gpui_component::highlighter::SyntaxHighlighter;

use super::engine::TextSelection;
use super::host::{SelectionHost, on_press, selection_text};
use super::model::SelectableLines;
use super::text::TextLines;
use crate::components::ui_kit::with_copy_menu;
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

/// Sorted, apart byte ranges of a whole text and how each is drawn.
type Styles = [(Range<usize>, HighlightStyle)];

/// One element per line of `text`, painted as the lines of `surface`.
pub(crate) fn line_rows(
    sel: &TextSelection,
    surface: usize,
    text: &str,
    colors: &Colors,
) -> Vec<Div> {
    styled_rows(sel, surface, text, &[], colors)
}

/// `line_rows`, each line coloured by the part of `styles` it holds.
fn styled_rows(
    sel: &TextSelection,
    surface: usize,
    text: &str,
    styles: &Styles,
    colors: &Colors,
) -> Vec<Div> {
    let lines = TextLines::new(text);
    (0..lines.line_count())
        .map(|i| {
            let paint = sel.paint(surface, i, colors);
            let line = lines.line_text(i).into_owned();
            let (start, len) = (lines.start(i), line.len());
            let own = styles
                .iter()
                .filter(|(r, _)| r.end > start && r.start < start + len)
                .map(|(r, style)| {
                    (
                        r.start.max(start) - start..r.end.min(start + len) - start,
                        *style,
                    )
                })
                .collect();
            paint.track(div()).child(paint.styled(line, 0, own))
        })
        .collect()
}

/// How `lang`'s highlighter colours `text`, in the code editors' colours.
fn code_styles(text: &str, lang: &str, cx: &App) -> Vec<(Range<usize>, HighlightStyle)> {
    let mut highlighter = SyntaxHighlighter::new(lang);
    highlighter.update(None, &Rope::from(text), None);
    let theme = &gpui_component::Theme::global(cx).highlight_theme;
    highlighter.styles(&(0..text.len()), theme)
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
    lines_on(sel, surface, text.into(), &[], cx)
}

/// `text`, code in `lang`, coloured as the code editors colour it, as
/// surface `surface` of the host; its right click menu offers Copy.
pub(crate) fn selectable_code<V: SelectionHost>(
    sel: &TextSelection,
    surface: usize,
    text: SharedString,
    lang: &str,
    cx: &Context<V>,
) -> impl IntoElement + use<V> {
    let styles = code_styles(&text, lang, cx);
    copy_menu(lines_on(sel, surface, text, &styles, cx), surface, cx)
}

fn lines_on<V: SelectionHost>(
    sel: &TextSelection,
    surface: usize,
    text: SharedString,
    styles: &Styles,
    cx: &Context<V>,
) -> Stateful<Div> {
    let theme = crate::theme::current(cx);
    let rows = styled_rows(sel, surface, &text, styles, &theme.colors);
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
