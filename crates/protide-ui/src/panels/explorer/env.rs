use super::env_input::{ordered, selected_bytes};
use super::render_inputs::{FIELD_CHAR_W, FIELD_PAD};
use super::*;
use gpui::{Context, Window};

impl ExplorerPanel {
    /// Write the environments to the open workspace. Called after every change.
    pub(super) fn persist_envs(&self) {
        if let Some(ws) = &self.workspace_path
            && let Err(e) = self.env_state.save(ws)
        {
            warn!("Failed to save environments for {}: {}", ws.display(), e);
        }
    }

    pub(super) fn select_environment(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        self.env_state.set_active(index);
        self.persist_envs();
        self.env_dropdown_open = false;
        cx.notify();
    }

    /// Select an environment and show its editor in the Environments view.
    pub(super) fn open_env_editor_for(&mut self, index: usize, cx: &mut Context<Self>) {
        self.env_state.set_active(Some(index));
        self.persist_envs();
        // The edit button edits; only "New Environment" creates one.
        if self.show_new_env_input {
            self.cancel_new_env(cx);
        }
        self.env_dropdown_open = false;
        self.show_view(SidebarView::Environments, cx);
    }

    pub(super) fn add_variable(&mut self, cx: &mut Context<Self>) {
        if let Some(env) = self.env_state.active_mut() {
            let key = (env.variables.len() + 1..)
                .map(|n| format!("var_{n}"))
                .find(|key| !env.variables.contains_key(key))
                .unwrap_or_default();
            env.set(key, "");
            self.persist_envs();
            cx.notify();
        }
    }

    pub(crate) fn remove_variable(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(env) = self.env_state.active_mut() {
            env.remove(key);
            self.persist_envs();
            cx.notify();
        }
    }

    pub(super) fn start_new_env(&mut self, cx: &mut Context<Self>) {
        self.show_new_env_input = true;
        self.new_env_name = String::new();
        self.active_edit = Some(EnvEditTarget::NewEnvName);
        self.edit_selection = 0..0;
        cx.notify();
    }

    pub(super) fn create_new_env(&mut self, cx: &mut Context<Self>) {
        if !self.new_env_name.trim().is_empty() {
            let env = Environment::new(self.new_env_name.trim());
            self.env_state.add_environment(env);
            let new_index = self.env_state.environments.len() - 1;
            self.env_state.set_active(Some(new_index));
            self.persist_envs();
        }
        self.show_new_env_input = false;
        self.new_env_name.clear();
        self.active_edit = None;
        cx.notify();
    }

    pub(super) fn cancel_new_env(&mut self, cx: &mut Context<Self>) {
        self.show_new_env_input = false;
        self.new_env_name.clear();
        self.active_edit = None;
        cx.notify();
    }

    pub(super) fn delete_environment(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.env_state.environments.len() > 1 {
            self.env_state.remove_environment(index);
            self.persist_envs();
            cx.notify();
        }
    }

    pub(super) fn start_editing(
        &mut self,
        target: EnvEditTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_edit = Some(target);
        let text_len = self.get_edit_text(target).chars().count();
        self.edit_selection = text_len..text_len;
        self.edit_focus.focus(window, cx);
        self._edit_blur_sub = Some(cx.on_blur(&self.edit_focus, window, |this, _, cx| {
            this.stop_editing(cx);
        }));
        cx.notify();
    }

    pub(super) fn stop_editing(&mut self, cx: &mut Context<Self>) {
        self.active_edit = None;
        self.edit_selection = 0..0;
        self.edit_is_selecting = false;
        cx.notify();
    }

    pub(super) fn get_edit_text(&self, target: EnvEditTarget) -> String {
        match target {
            EnvEditTarget::VarKey(i) => self
                .env_state
                .active()
                .and_then(|e| e.variables.keys().nth(i).cloned())
                .unwrap_or_default(),
            EnvEditTarget::VarValue(i) => self
                .env_state
                .active()
                .and_then(|e| e.variables.values().nth(i).cloned())
                .unwrap_or_default(),
            EnvEditTarget::NewEnvName => self.new_env_name.clone(),
        }
    }

    pub(super) fn set_edit_text(
        &mut self,
        target: EnvEditTarget,
        text: String,
        cx: &mut Context<Self>,
    ) {
        match target {
            EnvEditTarget::VarKey(i) => {
                let entry = self.env_state.active().and_then(|env| {
                    env.variables
                        .iter()
                        .nth(i)
                        .map(|(k, v)| (k.clone(), v.clone()))
                });
                if let Some((old_key, value)) = entry {
                    // Refuse to rename a variable's key onto an existing *different*
                    // key - that would silently destroy the other variable via the
                    // key replace below.
                    let collides = text != old_key
                        && self
                            .env_state
                            .active()
                            .map(|env| env.variables.contains_key(&text))
                            .unwrap_or(false);
                    if collides {
                        let message = format!(
                            "Cannot rename variable '{}' to '{}': a variable with that name already exists.",
                            old_key, text
                        );
                        if let Some(win) = self.main_window.upgrade() {
                            win.update(cx, |win, cx| {
                                win.show_modal("Rename Failed", message, cx);
                            });
                        }
                        return;
                    }
                    if let Some(env) = self.env_state.active_mut() {
                        // Same index, so the row under the cursor stays this
                        // variable; an empty key keeps the value until retyped.
                        env.variables.shift_remove(&old_key);
                        env.variables.shift_insert(i, text, value);
                        self.persist_envs();
                    }
                }
            }
            EnvEditTarget::VarValue(i) => {
                if let Some(env) = self.env_state.active_mut()
                    && let Some(key) = env.variables.keys().nth(i).cloned()
                {
                    env.variables.insert(key, text);
                    self.persist_envs();
                }
            }
            EnvEditTarget::NewEnvName => {
                self.new_env_name = text;
            }
        }
    }

    pub(super) fn save_edit_state(&mut self) {
        if let Some(target) = self.active_edit {
            let text = self.get_edit_text(target);
            self.edit_undo_stack
                .push_back((target, text, self.edit_selection.clone()));
            if self.edit_undo_stack.len() > 100 {
                self.edit_undo_stack.pop_front();
            }
            self.edit_redo_stack.clear();
        }
    }

    pub(super) fn edit_undo(&mut self, cx: &mut Context<Self>) {
        if let Some((target, text, selection)) = self.edit_undo_stack.pop_back() {
            let current_text = self.get_edit_text(target);
            self.edit_redo_stack
                .push_back((target, current_text, self.edit_selection.clone()));
            self.set_edit_text(target, text, cx);
            self.edit_selection = selection;
            cx.notify();
        }
    }

    pub(super) fn edit_redo(&mut self, cx: &mut Context<Self>) {
        if let Some((target, text, selection)) = self.edit_redo_stack.pop_back() {
            let current_text = self.get_edit_text(target);
            self.edit_undo_stack
                .push_back((target, current_text, self.edit_selection.clone()));
            self.set_edit_text(target, text, cx);
            self.edit_selection = selection;
            cx.notify();
        }
    }

    pub(super) fn update_env_scroll(&mut self, target: EnvEditTarget) {
        let char_width = FIELD_CHAR_W;
        let padding = FIELD_PAD * 2.0;
        let container_width = self
            .edit_input_widths
            .get(&target)
            .copied()
            .unwrap_or(200.0);
        let visible_width = (container_width - padding).max(40.0);
        let cursor_pos = self.edit_selection.end;
        let cursor_px = cursor_pos as f32 * char_width;
        let current_offset = self.edit_scroll_offsets.entry(target).or_insert(0.0);

        if cursor_px < *current_offset {
            *current_offset = cursor_px;
        } else if cursor_px > *current_offset + visible_width - char_width {
            *current_offset = cursor_px - visible_width + char_width;
        }
        if *current_offset < 0.0 {
            *current_offset = 0.0;
        }
    }

    pub(super) fn insert_text(
        &mut self,
        target: EnvEditTarget,
        text: &str,
        cx: &mut Context<Self>,
    ) {
        self.save_edit_state();
        let mut current = self.get_edit_text(target);
        let start = ordered(&self.edit_selection).start;
        current.replace_range(selected_bytes(&current, &self.edit_selection), text);
        let pos = start + text.chars().count();
        self.edit_selection = pos..pos;
        self.set_edit_text(target, current, cx);
        self.update_env_scroll(target);
        cx.notify();
    }

    pub(super) fn reorder_env_var(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if let Some(env) = self.env_state.active_mut() {
            let len = env.variables.len();
            if from < len && to < len {
                env.variables.move_index(from, to);
                self.persist_envs();
            }
        }
        cx.notify();
    }

    /// Calculate character index from x position
    pub(super) fn edit_index_for_x(&self, x: f32, char_width: f32) -> usize {
        if let Some(target) = self.active_edit {
            let char_count = self.get_edit_text(target).chars().count();
            if x <= 0.0 {
                0
            } else {
                let approx_char = (x / char_width) as usize;
                approx_char.min(char_count)
            }
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EnvEditTarget, ExplorerPanel};
    use crate::main_window::SidebarView;
    use gpui::{AppContext as _, TestAppContext, WeakEntity};
    use protide_core::models::Environment;

    /// A panel whose active environment holds exactly `vars`, in order.
    fn with_vars(cx: &mut TestAppContext, vars: &[(&str, &str)]) -> gpui::Entity<ExplorerPanel> {
        let panel = cx.new(|cx| ExplorerPanel::new(cx, WeakEntity::new_invalid()));
        panel.update(cx, |p, _| {
            let mut env = Environment::new("Test");
            for (key, value) in vars {
                env.set(*key, *value);
            }
            p.env_state.add_environment(env);
            let last = p.env_state.environments.len() - 1;
            p.env_state.set_active(Some(last));
        });
        panel
    }

    fn vars(p: &ExplorerPanel) -> Vec<(String, String)> {
        let env = p.env_state.active().expect("an active environment");
        env.variables
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    // FIXED: a key edit removed the variable and appended it renamed, so the
    // next keystroke edited the variable that slid into its row, and an
    // emptied key deleted the variable and its value.
    #[gpui::test]
    fn editing_a_key_keeps_the_variable_in_its_row(cx: &mut TestAppContext) {
        let panel = with_vars(cx, &[("a", "1"), ("b", "2")]);
        panel.update(cx, |p, cx| {
            p.active_edit = Some(EnvEditTarget::VarKey(0));
            p.edit_selection = 1..1;
            p.insert_text(EnvEditTarget::VarKey(0), "x", cx);
            p.insert_text(EnvEditTarget::VarKey(0), "y", cx);
            assert_eq!(
                vars(p),
                [("axy".into(), "1".into()), ("b".into(), "2".into())]
            );
            p.edit_selection = 0..3;
            p.insert_text(EnvEditTarget::VarKey(0), "", cx);
            assert_eq!(
                vars(p),
                [(String::new(), "1".into()), ("b".into(), "2".into())]
            );
        });
    }

    // FIXED: a new variable was named `var_{len+1}`, which could be a key in
    // use, and `set` then blanked that variable's value.
    #[gpui::test]
    fn adding_a_variable_never_reuses_a_key(cx: &mut TestAppContext) {
        let panel = with_vars(cx, &[("var_2", "keep")]);
        panel.update(cx, |p, cx| {
            p.add_variable(cx);
            assert_eq!(
                vars(p),
                [
                    ("var_2".into(), "keep".into()),
                    ("var_3".into(), String::new())
                ]
            );
        });
    }

    /// REGRESSION: a New Environment form left open survived closing the
    /// editor, so the edit icon reopened on "Create New Environment"
    /// instead of the selected environment's variables.
    #[gpui::test]
    fn the_edit_icon_opens_the_selected_environment_not_the_new_form(cx: &mut TestAppContext) {
        let panel = cx.new(|cx| ExplorerPanel::new(cx, WeakEntity::new_invalid()));
        panel.update(cx, |p, cx| {
            p.start_new_env(cx);
            p.open_env_editor_for(1, cx);
            assert_eq!(p.view, SidebarView::Environments);
            assert_eq!(p.env_state.active_index, Some(1));
            assert!(!p.show_new_env_input);
            assert!(p.active_edit.is_none());
        });
    }
}
