//! ActionRow: a reusable row whose ghost action buttons show on hover.
//!
//! Hover visibility is implemented with GPUI's `.group()` / `.group_hover()`
//! mechanism: action icons use no `on_scroll_wheel` or `on_mouse_move`
//! handlers, so they never intercept scroll events.  Only `on_click` on the
//! action buttons calls `cx.stop_propagation()` to block the row click.

use gpui::{
    AnyElement, App, ClickEvent, Div, ElementId, Hsla, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Pixels, Role, SharedString, Stateful, Window, div, prelude::*, px,
};

use crate::theme;

/// Boxed GPUI event handler, generic over the event type it receives.
type Handler<E> = Box<dyn Fn(&E, &mut Window, &mut App) + 'static>;

/// A list row (explorer, history, environments) whose actions appear on
/// hover without ever taking a scroll event from the list.
pub struct ActionRow {
    id: ElementId,
    group: SharedString,
    label: SharedString,
    role: Role,
    /// A folder's open state; `None` for rows that do not expand.
    expanded: Option<bool>,
    height: Pixels,
    selected: bool,
    accent: Hsla,
    selected_bg: Hsla,
    row_hover: Hsla,
    /// Ghost action elements revealed at full opacity when the row is hovered.
    actions: Vec<AnyElement>,
    /// Main content elements.
    content: Vec<AnyElement>,
    on_click: Option<Handler<ClickEvent>>,
    on_right_click: Option<Handler<MouseDownEvent>>,
}

impl ActionRow {
    /// A row with the theme's selection and hover colours, announced to
    /// screen readers as `role` (`TreeItem` in a tree, `ListItem` in a list)
    /// named `label`.
    ///
    /// `group` must be unique per row: use the item index or a stable key.
    pub fn new(
        id: impl Into<ElementId>,
        group: impl Into<SharedString>,
        label: impl Into<SharedString>,
        role: Role,
        theme: &theme::Theme,
    ) -> Self {
        Self {
            id: id.into(),
            group: group.into(),
            label: label.into(),
            role,
            expanded: None,
            height: px(28.0),
            selected: false,
            accent: theme.colors.accent,
            selected_bg: theme.colors.bg_elevated,
            row_hover: theme.colors.row_hover,
            actions: vec![],
            content: vec![],
            on_click: None,
            on_right_click: None,
        }
    }

    pub fn height(mut self, h: Pixels) -> Self {
        self.height = h;
        self
    }

    pub fn selected(mut self, v: bool) -> Self {
        self.selected = v;
        self
    }

    /// Mark the row as a folder, open while `v`.
    pub fn expanded(mut self, v: bool) -> Self {
        self.expanded = Some(v);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Box::new(handler));
        self
    }

    pub fn on_right_click(
        mut self,
        handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_right_click = Some(Box::new(handler));
        self
    }

    /// Append a ghost action element (shown on hover via group_hover).
    pub fn action(mut self, el: impl IntoElement) -> Self {
        self.actions.push(el.into_any_element());
        self
    }

    /// Append a main content element.
    pub fn child(mut self, el: impl IntoElement) -> Self {
        self.content.push(el.into_any_element());
        self
    }
}

impl IntoElement for ActionRow {
    type Element = AnyElement;

    fn into_element(self) -> AnyElement {
        self.into_div().into_any_element()
    }
}

impl ActionRow {
    /// The row's element, kept typed so tests can read its a11y node.
    fn into_div(self) -> Stateful<Div> {
        let group = self.group.clone();
        let has_actions = !self.actions.is_empty();
        let accent = self.accent;
        let row_hover = self.row_hover;

        div()
            .id(self.id)
            .role(self.role)
            .aria_label(self.label)
            .when_some(self.expanded, |el, open| el.aria_expanded(open))
            .group(group.clone())
            // relative so absolutely positioned guide lines resolve against this row
            .relative()
            .w_full()
            .h(self.height)
            .flex()
            .items_center()
            .cursor_pointer()
            // The selected row: raised with a 2px accent bar on its left edge.
            .when(self.selected, |el| {
                el.bg(self.selected_bg)
                    .shadow(crate::components::ui_kit::left_bar(accent))
            })
            .when(!self.selected, |el| el.hover(|s| s.bg(row_hover)))
            .when_some(self.on_click, |el, h| el.on_click(h))
            .when_some(self.on_right_click, |el, h| {
                el.on_mouse_down(MouseButton::Right, h)
            })
            .children(self.content)
            // Action container: always in layout (keeps the spacing at the right edge),
            // invisible normally, visible when the row group is hovered.
            // No scroll or wheel handlers, so nothing interferes with parent scrollers.
            .when(has_actions, |el| {
                el.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(1.0))
                        .pr(px(2.0))
                        .invisible()
                        .group_hover(group, |s| s.visible())
                        .children(self.actions),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::accesskit::Node;
    use gpui::{Element, TestAppContext};

    /// The node `row` writes, after checking it is a `role` named `label`.
    fn node(row: ActionRow, role: Role, label: &str) -> Node {
        let el = row.into_div();
        let mut node = Node::new(Role::Unknown);
        el.write_a11y_info(&mut node);
        assert_eq!(el.a11y_role(), Some(role));
        assert_eq!(node.label(), Some(label));
        node
    }

    #[gpui::test]
    fn a_row_is_a_named_item_and_a_folder_reports_whether_it_is_open(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        cx.update(|cx| {
            let theme = theme::current(cx);
            let row = |role| ActionRow::new("r", "g", "users", role, &theme);
            let item = node(row(Role::ListItem), Role::ListItem, "users");
            assert_eq!(item.is_expanded(), None);
            for open in [true, false] {
                let folder = node(row(Role::TreeItem).expanded(open), Role::TreeItem, "users");
                assert_eq!(folder.is_expanded(), Some(open));
            }
        });
    }
}
