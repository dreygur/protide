use std::collections::HashSet;

use gpui::{ClickEvent, Modifiers, Role, SharedString, Stateful, div, prelude::*, px};

use super::lines::row_line_text;
use super::row_content::render_json_row_content;
use super::{
    CHEVRON_W, GUTTER_FONT, GUTTER_W, Gutter, INDENT_W, JsonRow, JsonRowActions, ROW_H, RowKind,
    RowLayout,
};
use crate::components::icons::{ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT, ICON_SM, icon};
use crate::components::selection::LinePaint;

/// A single click with no modifier that did not move: a double click or a
/// drag selects text, and a shift click extends the selection, so none of
/// them folds and clears what it selected. The second press of a double
/// click arrives with a release counting one, hence the press is read.
fn plain_press(event: &ClickEvent) -> bool {
    match event {
        ClickEvent::Mouse(click) => {
            click.down.click_count == 1
                && click.down.position == click.up.position
                && click.up.modifiers == Modifiers::none()
        }
        _ => event.click_count() == 1,
    }
}

/// Row `i` of `rows`, numbered from 1, selectable through `paint`.
/// `expanded` holds the leaf paths whose long string is shown in full.
pub(crate) fn render_json_row(
    rows: &[JsonRow],
    i: usize,
    colors: &crate::theme::Colors,
    actions: &JsonRowActions,
    layout: RowLayout,
    expanded: &HashSet<String>,
    paint: &LinePaint,
) -> Stateful<gpui::Div> {
    let row = &rows[i];
    let line_num = i + 1;
    let guide_color = colors.border;
    let hover_bg = colors.hover_overlay;
    let depth = row.depth;
    let wrap_mode = layout.wrap;

    // Gutter: the line number, aligned right
    // In wrap mode: padded at the top so the number aligns with the first text line.
    let gutter = if wrap_mode {
        div()
            .w(px(GUTTER_W))
            .flex_shrink_0()
            .flex()
            .items_start()
            .justify_end()
            .pt(px(4.0))
            .pr(px(8.0))
            .text_size(px(GUTTER_FONT))
            .text_color(colors.text_muted)
            .child(SharedString::from(line_num.to_string()))
    } else {
        div()
            .w(px(GUTTER_W))
            .h(px(ROW_H))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_end()
            .pr(px(8.0))
            .text_size(px(GUTTER_FONT))
            .text_color(colors.text_muted)
            .child(SharedString::from(line_num.to_string()))
    };

    // Indent guide pillars: one per depth level.
    // In wrap mode each pillar uses self_stretch() so it fills the full (variable) row height,
    // and the 1px inner line uses h_full() to span that stretched height.
    let guides: Vec<gpui::AnyElement> = (0..depth)
        .map(|_| {
            let g = div()
                .w(px(INDENT_W))
                .flex_shrink_0()
                .flex()
                .justify_center();
            let g = if wrap_mode {
                g.self_stretch()
            } else {
                g.h(px(ROW_H))
            };
            g.child(div().w(px(1.0)).h_full().flex_shrink_0().bg(guide_color))
                .into_any_element()
        })
        .collect();

    // Chevron column: aligned to the top in wrap mode so it sits next to the first text line
    let is_open = matches!(&row.kind, RowKind::Open { .. });
    let is_folded = matches!(&row.kind, RowKind::Folded { .. });
    let chevron = {
        let c = div()
            .w(px(CHEVRON_W))
            .flex_shrink_0()
            .flex()
            .justify_center();
        let c = if wrap_mode {
            c.items_start().pt(px(2.0))
        } else {
            c.items_center().h(px(ROW_H))
        };
        c.when(is_open, |el| {
            el.child(icon(ICON_CHEVRON_DOWN, ICON_SM, colors.text_secondary))
        })
        .when(is_folded, |el| {
            el.child(icon(ICON_CHEVRON_RIGHT, ICON_SM, colors.text_secondary))
        })
    };

    let content = render_json_row_content(rows, i, colors, actions, wrap_mode, expanded, paint);

    // Click path for collapsible rows
    let click_path: Option<String> = match &row.kind {
        RowKind::Open { path, .. } => Some(path.clone()),
        RowKind::Folded { path, .. } => Some(path.clone()),
        _ => None,
    };
    let can_click = click_path.is_some();

    // Outer row: variable height in wrap mode, fixed in perf mode.
    // items_start keeps the gutter and chevron at the top; guide pillars override via self_stretch().
    let row_div = if wrap_mode {
        paint
            .track(div())
            .id(line_num)
            .w_full()
            .min_h(px(ROW_H))
            .flex()
            .items_start()
    } else {
        paint
            .track(div())
            .id(line_num)
            .w_full()
            .h(px(ROW_H))
            .flex()
            .items_center()
            .overflow_hidden()
    };
    let row_div = row_div
        .map(|el| {
            if can_click {
                el.cursor_pointer()
            } else {
                el.cursor_text()
            }
        })
        .hover(|s| s.bg(hover_bg));

    let row_div = row_div
        .when(layout.gutter == Gutter::LineNumbers, |el| el.child(gutter))
        .children(guides)
        .child(chevron)
        .child(content);

    let Some(path) = click_path else {
        return row_div;
    };
    let fold = actions.fold.clone();
    row_div
        .role(Role::Button)
        .aria_label(row_line_text(row).into_owned())
        .aria_expanded(is_open)
        .on_click(move |event, _, cx| {
            if plain_press(event) {
                fold(path.clone(), cx);
            }
        })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::rc::Rc;

    use gpui::accesskit::Node;
    use gpui::{Element, Role, TestAppContext};

    use super::render_json_row;
    use crate::components::json_tree::{Gutter, JsonRowActions, RowLayout, flatten_json};
    use crate::components::selection::TextSelection;

    #[gpui::test]
    fn a_fold_row_is_a_button_named_by_its_line_and_open_state(cx: &mut TestAppContext) {
        let mut rows = Vec::new();
        flatten_json(
            &serde_json::json!({"a": {"b": 1}}),
            &HashSet::new(),
            &mut rows,
        );
        let actions = JsonRowActions {
            fold: Rc::new(|_, _| {}),
            expand: Rc::new(|_, _| {}),
        };
        let layout = RowLayout {
            wrap: false,
            gutter: Gutter::Hidden,
        };
        cx.update(|cx| {
            let colors = crate::theme::Colors::dark();
            let selection = TextSelection::new(None, cx);
            let row = |i| {
                let paint = selection.paint(0, i, &colors);
                render_json_row(&rows, i, &colors, &actions, layout, &HashSet::new(), &paint)
            };
            let fold = row(1);
            let mut node = Node::new(Role::Unknown);
            fold.write_a11y_info(&mut node);
            assert_eq!(fold.a11y_role(), Some(Role::Button));
            assert_eq!(node.label(), Some("\"a\": {"));
            assert_eq!(node.is_expanded(), Some(true));
            assert_eq!(row(2).a11y_role(), None, "a leaf is read only text");
        });
    }
}
