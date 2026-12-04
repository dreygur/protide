use super::*;
use crate::components::ui_kit::{AlertButtons, ButtonKind, alert_shell, button, open_alert};
use crate::theme::text;
use gpui::{Context, Div, Stateful, Window, px};

const RESET_WARNING: &str = "Every peer paired with this device drops out of sync and has to \
    pair again.";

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

    /// Ask before resetting the sync group; only a click on Reset resets.
    fn open_reset_group_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The flyout is a deferred overlay and would paint over the dialog.
        self.presence.show_pairing = false;
        let this = cx.entity().downgrade();
        open_alert(window, cx, move |alert, _, cx| {
            let this = this.clone();
            let buttons = AlertButtons::danger("Reset", move |_, cx| {
                this.update(cx, |this, cx| this.reset_sync_group(cx)).ok();
            });
            alert_shell(alert, "Reset sync group?", RESET_WARNING, buttons, cx)
        });
    }

    /// The flyout's "Reset sync group" button.
    pub(super) fn render_reset_group_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        button(
            "reset-sync-group",
            "Reset sync group",
            ButtonKind::Ghost,
            cx,
        )
        .h(px(24.0))
        .text_size(px(text::META))
        .on_click(cx.listener(|this, _, window, cx| this.open_reset_group_dialog(window, cx)))
        .child("Reset sync group")
    }
}
