use super::*;
use crate::components::json_tree::{JsonRowActions, flatten_json, toggle_fold};

/// Items shown in the JSON right-click context menu
#[derive(Clone, Debug)]
pub struct JsonCtxMenu {
    pub x: f32,
    pub y: f32,
    pub items: Vec<(String, String)>, // (label, clipboard_value)
}

impl ResponsePanel {
    /// A fold moves the rows below it, so the selection follows them or,
    /// when its own rows went, goes.
    pub(super) fn toggle_json_collapse(&mut self, path: String, cx: &mut Context<Self>) {
        let Some(value) = &self.json_value else {
            return;
        };
        let changed = toggle_fold(
            value,
            &mut self.json_tree_collapsed,
            path,
            &mut self.json_rows,
        );
        if let Some((first, old, new)) = changed {
            self.text_selection
                .lines_replaced(json_select::JSON_SURFACE, first, old, new);
        }
        cx.notify();
    }

    pub(super) fn rebuild_json_rows(&mut self) {
        self.json_rows.clear();
        if let Some(json) = &self.json_value {
            flatten_json(
                json,
                0,
                None,
                "",
                &self.json_tree_collapsed,
                &mut self.json_rows,
            );
        }
    }

    /// Row clicks that fold blocks and expand long strings in this panel.
    pub(super) fn json_row_actions(cx: &Context<Self>) -> JsonRowActions {
        let fold_weak = cx.weak_entity();
        let expand_weak = cx.weak_entity();
        JsonRowActions {
            fold: std::rc::Rc::new(move |path, cx| {
                fold_weak
                    .update(cx, |this, cx| this.toggle_json_collapse(path, cx))
                    .ok();
            }),
            expand: std::rc::Rc::new(move |path, cx| {
                expand_weak
                    .update(cx, |this, cx| {
                        if !this.expanded_strings.remove(&path) {
                            this.expanded_strings.insert(path);
                        }
                        cx.notify();
                    })
                    .ok();
            }),
        }
    }
}
