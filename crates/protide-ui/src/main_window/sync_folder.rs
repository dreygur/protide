//! The collaboration flyout's sync folder: a shared folder (Dropbox, Drive,
//! a git checkout) the engine also syncs through, beside the network.

use super::overlays::flyout_button;
use super::select::SYNC_FOLDER;
use super::*;
use crate::components::ui_kit::ButtonKind;
use crate::panels::file_dialog::{self, Pick};
use crate::theme::{MONO_FONT, text};
use gpui::{Context, FontWeight, div, px};
use std::path::PathBuf;

const NO_FOLDER: &str = "Off. Pick a Dropbox, Drive or git folder to sync through it too.";

impl MainWindow {
    /// Sync through `folder` from now on, restarting a running engine on it.
    fn apply_sync_folder(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        let line = match &folder {
            Some(path) => format!("Syncing through {}", path.display()),
            None => "Folder sync off".to_string(),
        };
        self.sync_folder = folder;
        self.restart_sync(self.presence.enabled);
        self.console_panel.update(cx, |panel, cx| {
            panel.log(ConsoleEntry::team(line), cx);
        });
        cx.notify();
    }

    fn set_sync_folder(&mut self, folder: Option<PathBuf>, cx: &mut Context<Self>) {
        crate::prefs::set_sync_folder(folder.as_deref());
        self.apply_sync_folder(folder, cx);
    }

    fn choose_sync_folder(&mut self, cx: &mut Context<Self>) {
        file_dialog::prompt(
            cx,
            Pick::Folder,
            |dialog| dialog.set_title("Sync folder"),
            |this, folder, cx| this.set_sync_folder(Some(folder), cx),
        );
    }

    /// The flyout's sync folder section: the folder in use, then Choose and Stop.
    pub(super) fn render_sync_folder(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let folder = self.sync_folder.as_ref().map(|p| p.display().to_string());
        let has_folder = folder.is_some();

        div()
            .px(px(12.0))
            .py(px(10.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(text::BADGE))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text_muted)
                    .child("SYNC FOLDER"),
            )
            .child(
                div()
                    .text_size(px(text::HINT))
                    .when(has_folder, |el| {
                        el.font_family(MONO_FONT).text_color(c.text_primary)
                    })
                    .when(!has_folder, |el| el.text_color(c.text_soft))
                    .child(self.text(SYNC_FOLDER, folder.unwrap_or(NO_FOLDER.into()), cx)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .child(
                        flyout_button("sync-folder-choose", ButtonKind::Outline(None), cx)
                            .px(px(10.0))
                            .bg(c.hover)
                            .text_color(c.text_primary)
                            .child(if has_folder {
                                "Change Folder"
                            } else {
                                "Choose Folder"
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.choose_sync_folder(cx))),
                    )
                    .when(has_folder, |el| {
                        el.child(
                            flyout_button("sync-folder-stop", ButtonKind::Ghost, cx)
                                .px(px(10.0))
                                .child("Stop")
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.set_sync_folder(None, cx)),
                                ),
                        )
                    }),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::super::MainWindow;
    use gpui::TestAppContext;
    use protide_core::sync::SyncEngine;
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    /// REGRESSION: folder sync worked in the engine, but nothing in the app
    /// could ever give it a folder.
    #[gpui::test]
    fn a_chosen_folder_restarts_sync_through_it(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(gpui_component::Theme::default());
            crate::theme::init(cx);
            cx.set_global(crate::panels::RequestHistory::new());
        });
        let started: Rc<RefCell<Vec<Option<PathBuf>>>> = Rc::default();
        let log = started.clone();
        let (window, cx) = cx.add_window_view(|window, cx| {
            MainWindow::build(
                window,
                cx,
                Rc::new(move |folder| {
                    log.borrow_mut().push(folder);
                    SyncEngine::new(Default::default())
                }),
            )
        });
        let folder = PathBuf::from("/shared/Dropbox");

        window.update(cx, |mw, cx| {
            mw.presence.enabled = true;
            mw.apply_sync_folder(Some(folder.clone()), cx);
        });

        assert_eq!(started.borrow().last(), Some(&Some(folder)));
        window.read_with(cx, |mw, _| assert!(mw.sync_engine.is_some()));
    }
}
