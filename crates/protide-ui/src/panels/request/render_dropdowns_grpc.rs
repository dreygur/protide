//! The gRPC service and method pickers: a kit select with its listbox
//! anchored under it.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, ParentElement, Role, SharedString, Styled,
    Window, div, prelude::*, px,
};

use super::super::request_types::GrpcStreamingType;
use super::RequestPanel;
use crate::components::ui_kit::{listbox_option, menu_popup, menu_surface, select_trigger};
use crate::theme::{self, MONO_FONT, sizes, text};

/// Which of the two gRPC pickers.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum GrpcPicker {
    Service,
    Method,
}

/// The tinted streaming kind badge ("bidi", "server stream", ...).
pub(super) fn streaming_badge(kind: GrpcStreamingType, cx: &impl gpui::AppContext) -> gpui::Div {
    let grpc = theme::current(cx).colors.protocol_grpc;
    div()
        .flex_none()
        .px(px(5.0))
        .py(px(1.0))
        .bg(grpc.opacity(0.12))
        .font_family(MONO_FONT)
        .text_size(px(text::META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(grpc)
        .child(kind.label())
}

impl RequestPanel {
    fn grpc_picker_open(&self, picker: GrpcPicker) -> bool {
        match picker {
            GrpcPicker::Service => self.grpc_service_picker_open,
            GrpcPicker::Method => self.grpc_method_picker_open,
        }
    }

    /// The labelled select for `picker` and, while open, its listbox.
    pub(super) fn render_grpc_picker(
        &mut self,
        picker: GrpcPicker,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let c = theme::current(cx).colors;
        let open = self.grpc_picker_open(picker);
        let (label, id, value, placeholder, badge) = match picker {
            GrpcPicker::Service => (
                "Service",
                "grpc-service-selector",
                self.grpc_service.clone(),
                "Select service...",
                None,
            ),
            GrpcPicker::Method => (
                "Method",
                "grpc-method-selector",
                self.grpc_method.as_ref().map(|m| m.full_name.clone()),
                "Select method...",
                self.grpc_method
                    .as_ref()
                    .map(|m| m.streaming_type)
                    .filter(|t| *t != GrpcStreamingType::Unary),
            ),
        };
        let enabled = picker == GrpcPicker::Service || self.grpc_service.is_some();
        let shown = value.is_some();

        let trigger = select_trigger(
            id,
            label,
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .text_ellipsis()
                .when(!shown, |el| el.text_color(c.text_muted))
                .child(value.unwrap_or_else(|| placeholder.to_string())),
            open,
            cx,
        )
        .debug_selector(move || id.to_string())
        .w_full()
        .font_family(MONO_FONT)
        .when(!enabled, |el| el.cursor_default())
        .when_some(badge, |el, kind| el.child(streaming_badge(kind, cx)))
        .on_click(cx.listener(move |this, _, _, cx| match picker {
            GrpcPicker::Service => this.toggle_grpc_service_picker(cx),
            GrpcPicker::Method => this.toggle_grpc_method_picker(cx),
        }));

        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w_0()
            .child(
                div()
                    .text_size(px(text::META))
                    .text_color(c.text_secondary)
                    .child(label),
            )
            .child(div().relative().w_full().child(trigger).when(open, |el| {
                let entity = cx.entity();
                let menu = self.render_grpc_listbox(picker, cx);
                el.children(menu_popup(window, menu, move |_, cx| {
                    entity.update(cx, |this, cx| {
                        match picker {
                            GrpcPicker::Service => this.grpc_service_picker_open = false,
                            GrpcPicker::Method => this.grpc_method_picker_open = false,
                        }
                        cx.notify();
                    });
                }))
            }))
    }

    /// The options of `picker`: every service, or the selected service's methods.
    fn render_grpc_listbox(&self, picker: GrpcPicker, cx: &mut Context<Self>) -> AnyElement {
        let c = theme::current(cx).colors;
        let options: Vec<AnyElement> = match picker {
            GrpcPicker::Service => self
                .grpc_services
                .iter()
                .map(|svc| {
                    let selected = self.grpc_service.as_ref() == Some(svc);
                    let name = svc.clone();
                    let selector = format!("grpc-service-{svc}");
                    listbox_option(
                        SharedString::from(selector.clone()),
                        svc.clone(),
                        selected,
                        c.accent,
                        cx,
                    )
                    .debug_selector(move || selector)
                    .child(svc.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_grpc_service(name.clone(), cx);
                    }))
                    .into_any_element()
                })
                .collect(),
            GrpcPicker::Method => {
                let prefix = self
                    .grpc_service
                    .as_ref()
                    .map(|s| format!("{s}/"))
                    .unwrap_or_default();
                self.grpc_methods
                    .iter()
                    .filter(|m| m.full_name.starts_with(&prefix))
                    .map(|m| {
                        let selected = self
                            .grpc_method
                            .as_ref()
                            .is_some_and(|s| s.full_name == m.full_name);
                        let short = m.full_name.rsplit('/').next().unwrap_or(&m.full_name);
                        let selector = format!("grpc-method-{}", m.full_name);
                        let pick = m.clone();
                        listbox_option(
                            SharedString::from(selector.clone()),
                            short.to_string(),
                            selected,
                            c.accent,
                            cx,
                        )
                        .debug_selector(move || selector)
                        .child(short.to_string())
                        .when(m.streaming_type != GrpcStreamingType::Unary, |el| {
                            el.child(streaming_badge(m.streaming_type, cx).ml_auto())
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_grpc_method(pick.clone(), cx);
                        }))
                        .into_any_element()
                    })
                    .collect()
            }
        };
        let id = match picker {
            GrpcPicker::Service => "grpc-service-listbox",
            GrpcPicker::Method => "grpc-method-listbox",
        };
        menu_surface(id, Role::ListBox, cx)
            .absolute()
            .top(px(sizes::INPUT_SM + 4.0))
            .left_0()
            .w_full()
            .min_w(px(240.0))
            .max_h(px(240.0))
            .overflow_scroll()
            .font_family(MONO_FONT)
            .children(options)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use crate::panels::request::RequestPanel;
    use crate::panels::request_types::RequestMode;
    use crate::panels::response::ResponsePanel;
    use crate::test_support::init_theme;
    use gpui::{AppContext as _, Modifiers, TestAppContext, point, px};

    /// The picker opens under its select, a second click on the select
    /// closes it, and a mouse down anywhere else closes it too.
    #[gpui::test]
    async fn the_service_picker_toggles_and_closes_on_an_outside_click(cx: &mut TestAppContext) {
        init_theme(cx);
        let (p, cx) = cx.add_window_view(|window, cx| {
            let response = cx.new(|cx| ResponsePanel::new(window, cx));
            RequestPanel::new(window, cx, response)
        });
        p.update(cx, |p, cx| {
            p.grpc_services = vec!["chat.Greeter".into()];
            p.set_request_mode(RequestMode::Grpc, cx);
        });
        cx.run_until_parked();
        let trigger = cx.debug_bounds("grpc-service-selector").unwrap();
        let open =
            |cx: &mut gpui::VisualTestContext| p.read_with(cx, |p, _| p.grpc_service_picker_open);

        cx.simulate_click(trigger.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(open(cx));
        let option = cx.debug_bounds("grpc-service-chat.Greeter").unwrap();
        assert!(
            option.top() >= trigger.bottom(),
            "the listbox hangs under its select"
        );

        cx.simulate_click(trigger.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(!open(cx), "a second click on the select closes it");

        cx.simulate_click(trigger.center(), Modifiers::none());
        cx.run_until_parked();
        cx.simulate_click(point(px(2.0), px(2.0)), Modifiers::none());
        cx.run_until_parked();
        assert!(!open(cx), "a click outside closes it");
    }
}
