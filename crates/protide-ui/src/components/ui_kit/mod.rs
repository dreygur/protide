//! The UI kit: every screen builds its chrome from these pieces, so a look is
//! defined once. Colours come from `theme::current(cx).colors`, sizes from
//! `theme::sizes`, spacing from `theme::space`, type from `theme::text`.
//! Corners are square everywhere. Each builder returns a `Div` (or a
//! `Stateful<Div>` when it takes an id) for the caller to add children,
//! handlers, `.w()` and debug selectors. Every interactive builder takes a
//! `label` and sets the screen reader role and name itself; tooltips stay
//! the caller's.
//!
//! Also in `components` (ui_helpers), restyled to this kit:
//! - `icon_btn(id, label, icon, cx)`: 28px icon button, 16px icon.
//! - `toolbar_btn(id, label, cx)`: 32px neutral outline button (Save, the "..." More menu).
//! - `tab_item`: a tab in a `tab_strip` or `sub_strip`, accent underline when active.
//! - `tab_row`: the row tabs sit in; tabs that do not fit scroll sideways.
//! - `tooltip_text` / `tooltip_live` / `tooltip_keys`: the tooltip, optionally with kbd chips.
//!
//! Buttons (`button`):
//! - `button(id, label, ButtonKind, cx)`: 28px labelled button. `Primary` for the one
//!   main action, `Secondary` for the rest, `Ghost` for light actions,
//!   `Danger` for destructive confirmations, `Outline(tone)` for bordered
//!   text buttons (Saved!, Start, Stop), `Disabled` for an action that
//!   cannot run yet (Send before connecting).
//! - `checkbox(id, label, checked, cx)`: 16px checkbox; `checkbox_box` draws
//!   the box alone, for a row that is itself the checkbox.
//!
//! Fields (`field`):
//! - `field(focused, cx)`: text field frame with the focus ring; holds an `Input`.
//! - `input_field(state, label)`: a `field` holding an `Input` over `state` that
//!   finds its own focus, for renderers without a `Window`.
//! - `input_group(frame, id, label)`: names the box around a raw `Input`.
//! - `select_trigger(id, name, content, open, cx)`: framed select with chevron.
//! - `ghost_select(id, name, content, open, cx)`: frameless select inside a bar.
//!
//! Menus (`menu`), one look for every menu and dropdown:
//! - `menu_surface(id, role, cx)`: the floating surface (`Role::Menu` or
//!   `Role::ListBox`); position and size it.
//! - `menu_item(id, label, cx)`: 28px item; add icon, label, `kbd(..).ml_auto()`.
//! - `menu_separator(cx)`: rule between groups.
//! - `listbox_option(id, label, selected, color, cx)`: 32px option with a square dot.
//! - `menu_popup(window, menu, dismiss)`: opens a menu anchored to its trigger
//!   over a window wide layer that dismisses it on any outside mouse down; a
//!   right press then goes on, so a right click elsewhere opens its menu.
//! - `close_popups_on_escape(cx)`, called once at startup: Escape closes every
//!   open `menu_popup` first, even from a focused input; the window root
//!   calls `begin_popup_frame()` at the top of its render.
//! - `with_context_menu(el, items)`: a right click menu on `el` of
//!   `menu_action(label, icon, run)` / `copy_action(label, text)` items;
//!   `with_copy_menu(el, items)` for (label, text) Copy items; `.first()`
//!   opens it before anything inside `el` sees the press.
//!
//! Dialogs (`dialog`):
//! - `open_alert(window, cx, build)` / `close_alert(window, cx)`: every
//!   alert, centred; the window root draws `alert_layer(window, cx)` last.
//!   Fill one with `alert_shell(alert, title, description, AlertButtons, cx)`;
//!   `alert_button(id, label, kind, cx)` for an extra.
//! - `modal_backdrop(cx)` + `dialog_surface(width, cx)` + `dialog_header(title,
//!   close, cx)` + body + `dialog_footer(cx)`: framed dialogs.
//!
//! Tables (`table`):
//! - `kv_header(cx)`, `column_label(text, cx)`, `kv_row()`: key/value editors.
//! - `grip_handle(id, dragging, cx)`, `remove_btn(id, label, cx)`,
//!   `danger_remove_btn(id, label, cx)` (red at rest), `add_row(id, label, cx)`.
//! - `resize_handle(id, label, axis, active, cx)`: every 4px drag handle.
//! - `data_table(cx)`, `data_head(cx)`: bordered response tables.
//!
//! Chips (`chip`):
//! - `kbd(keys, KbdStyle, cx)`: one chip per key of a binding such as `secondary-enter`.
//! - `count_chip(text, tone, cx)`: neutral or tinted count.
//! - `status_dot(size, color, filled)`: square dot, hollow when not filled.
//!
//! Strips (`strip`):
//! - `tab_strip(cx)`: 36px tab bar. `sub_strip(cx)`: 32px bar under it.
//! - `dock_toolbar(title, cx)`: the 32px toolbar of a dock tab.
//! - `empty_state(icon, title, description, keys, cx)`: centred empty state;
//!   an empty description draws none.
//! - `empty_head(icon, title, tone, cx)` + `empty_description(cx)`: the same
//!   state built by hand, for a tinted tile or a selectable description.
//!
//! Surfaces (`surface`): `popover_shadow`, `tooltip_shadow`,
//! `focus_ring(color)`, and the inset accent bars `left_bar` (selected row,
//! rail button), `bottom_bar` (active tab), `top_bar` (drop target).

#[cfg(test)]
mod a11y_tests;
mod alert;
mod button;
mod chip;
mod context_menu;
mod dialog;
mod field;
mod menu;
mod strip;
mod surface;
mod table;

pub use super::ui_helpers::{
    counted, icon_btn, icon_btn_sized, tab_item, tab_row, tooltip_keys, tooltip_live, tooltip_text,
};
pub use alert::{alert_layer, close_alert, open_alert};
pub use button::{ButtonKind, button, checkbox, checkbox_box};
pub use chip::{KbdStyle, count_chip, kbd, key_glyphs, status_dot};
pub use context_menu::{MenuAction, copy_action, menu_action, with_context_menu, with_copy_menu};
pub use dialog::{
    AlertButtons, alert_button, alert_shell, dialog_footer, dialog_header, dialog_surface,
    modal_backdrop,
};
pub use field::{field, ghost_select, input_field, input_group, select_trigger};
pub use menu::{
    begin_popup_frame, close_popups_on_escape, listbox_option, menu_item, menu_popup,
    menu_separator, menu_surface,
};
pub use strip::{dock_toolbar, empty_description, empty_head, empty_state, sub_strip, tab_strip};
pub(in crate::components) use surface::{bottom_bar, tooltip_shadow};
pub use surface::{focus_ring, left_bar, popover_shadow, top_bar};
pub use table::{
    add_row, column_label, danger_remove_btn, data_head, data_table, grip_handle, kv_header,
    kv_row, remove_btn, resize_handle,
};
