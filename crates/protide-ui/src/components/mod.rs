//! Shared UI components

pub mod action_row;
mod auto_pair;
pub(crate) mod clip;
mod code_editor;
pub(crate) mod edit_keys;
pub mod icons;
pub(crate) mod json_tree;
pub(crate) mod message_log;
pub mod selectable_text;
pub(crate) mod selection;
pub mod text_view;
mod ui_helpers;
pub mod word_select;

pub use action_row::ActionRow;
pub use code_editor::{FormatCode, code_editor};
pub use ui_helpers::{
    code_input, ghost_action_btn, icon_btn, read_only_input, tab_item, toolbar_btn, tooltip_live,
    tooltip_text,
};

pub use text_view::{render_text_view_with_max, render_text_view_with_max_scrolled};
pub use word_select::{find_word_end, find_word_start};
