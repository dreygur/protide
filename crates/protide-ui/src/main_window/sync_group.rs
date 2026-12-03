use super::*;
use crate::components::ui_kit::{ButtonKind, alert_shell, button};
use crate::theme::text;
use gpui::{Context, Div, InteractiveElement, Stateful, WeakEntity, Window, px};
use gpui_component::WindowExt;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::dialog::DialogFooter;

const RESET_WARNING: &str = "Every peer paired with this device drops out of sync and has to \
    pair again.";

/// Cancel, then Reset rightmost. Reset moves `this` to a new sync group.
fn reset_footer(this: WeakEntity<MainWindow>) -> DialogFooter {
    DialogFooter::new()
        .child(
            Button::new("reset-group-cancel")
                .debug_selector(|| "reset-group-cancel".to_string())
                .label("Cancel")
                .on_click(|_, window, cx| window.close_dialog(cx)),
        )
        .child(
            Button::new("reset-group-confirm")
                .debug_selector(|| "reset-group-confirm".to_string())
                .label("Reset")
                .danger()
                .on_click(move |_, window, cx| {
                    this.update(cx, |this, cx| this.reset_sync_group(cx)).ok();
                    window.close_dialog(cx);
                }),
        )
}

impl MainWindow {
    /// Move to a new sync group of our own and keep it in the keychain, so
    /// every peer paired before is revoked.
    fn reset_sync_group(&mut self, cx: &mut Context<Self>) {
        let Some(secret) = self.sync_engine.as_mut().and_then(|e| e.reset_group()) else {
            return;
        };
        crate::session::save_group_secret(&secret);
        self.presence.reset_connection();
        self.console_panel.update(cx, |panel, cx| {
            panel.log(
                ConsoleEntry::team("Sync group reset: paired peers must pair again".to_string()),
                cx,
            );
        });
        cx.notify();
    }

    /// Ask before resetting the sync group; Cancel and Escape do nothing.
    fn open_reset_group_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The flyout is a deferred overlay and would paint over the dialog.
        self.presence.show_pairing = false;
        let this = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let this = this.clone();
            alert_shell(alert, "Reset sync group?", RESET_WARNING, cx).footer(reset_footer(this))
        });
    }

    /// The flyout's "Reset sync group" button.
    pub(super) fn render_reset_group_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        button("reset-sync-group", ButtonKind::Ghost, cx)
            .h(px(24.0))
            .text_size(px(text::META))
            .on_click(cx.listener(|this, _, window, cx| this.open_reset_group_dialog(window, cx)))
            .child("Reset sync group")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::ui_kit::ALERT_WIDTH;
    use crate::test_support::{init_theme, painted};
    use gpui::{IntoElement, ParentElement, Render, Styled, TestAppContext, div};

    struct Footer;

    impl Render for Footer {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .debug_selector(|| "alert-footer".to_string())
                .w(px(ALERT_WIDTH))
                .child(reset_footer(WeakEntity::new_invalid()))
        }
    }

    #[gpui::test]
    async fn the_alert_action_sits_at_the_footer_right_edge(cx: &mut TestAppContext) {
        init_theme(cx);
        let (_, cx) = cx.add_window_view(|_, _| Footer);
        cx.run_until_parked();
        let footer = painted(cx, "alert-footer".to_string());
        let cancel = painted(cx, "reset-group-cancel".to_string());
        let reset = painted(cx, "reset-group-confirm".to_string());
        assert_eq!(reset.right(), footer.right(), "the action is rightmost");
        assert!(cancel.right() <= reset.left(), "Cancel sits left of it");
    }
}
