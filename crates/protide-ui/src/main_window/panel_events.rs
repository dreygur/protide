use gpui::{Context, Entity, Subscription};

use super::MainWindow;
use crate::panels::{
    ExplorerEvent, ExplorerPanel, RequestEvent, RequestPanel, ResponseEvent, ResponsePanel,
};

impl MainWindow {
    /// The window's reactions to the events its panels emit.
    pub(super) fn subscribe_panels(
        explorer: &Entity<ExplorerPanel>,
        response_panel: &Entity<ResponsePanel>,
        request_panel: &Entity<RequestPanel>,
        cx: &mut Context<Self>,
    ) -> [Subscription; 3] {
        [
            cx.subscribe(explorer, |this, _, event: &ExplorerEvent, cx| {
                let ExplorerEvent::ShowView(view) = *event;
                this.show_sidebar_view(view, cx);
            }),
            cx.subscribe(response_panel, |this, _, event: &ResponseEvent, cx| {
                let ResponseEvent::ToggleCollapse = event;
                this.response_collapsed = !this.response_collapsed;
                cx.notify();
            }),
            // LAN peers see each finished request, only while collaborating.
            cx.subscribe(request_panel, |this, _, event: &RequestEvent, _| {
                let RequestEvent::HttpFinished {
                    name,
                    status,
                    time_ms,
                    method,
                    url,
                } = event;
                if let Some(engine) = &this.sync_engine {
                    engine.broadcast_live_activity(name, *status, *time_ms, method, url);
                }
            }),
        ]
    }
}
