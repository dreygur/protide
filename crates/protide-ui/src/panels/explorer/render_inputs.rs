use super::*;
use crate::components::ui_kit::input_field;
use gpui::{
    Context, IntoElement, MouseButton, ParentElement, SharedString, Styled, Window, div, px,
};

/// Narrowest a fixed width env field may get.
const MIN_FIELD_W: f32 = 40.0;
/// Gap between the rename field and the row's right edge.
const RENAME_GAP: f32 = 6.0;

impl ExplorerPanel {
    /// The input over env cell `target`: `width` px wide, or filling the row
    /// when `None`.
    pub(super) fn render_text_input(
        &mut self,
        id: impl Into<SharedString>,
        target: EnvEditTarget,
        width: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let label = match target {
            EnvEditTarget::VarKey(_) => "Variable name",
            EnvEditTarget::VarValue(_) => "Variable value",
            EnvEditTarget::NewEnvName => "Environment name",
        };
        let input = self.cell_input(target, window, cx);
        let selector = id.into().to_string();
        div()
            .debug_selector(move || selector.clone())
            .when_some(width, |el, w| {
                el.flex_none().w(px(w)).min_w(px(MIN_FIELD_W))
            })
            .when(width.is_none(), |el| el.flex_1().min_w(px(0.0)))
            .child(input_field(&input, label).w_full())
    }

    /// The rename field over a tree row's name.
    pub(super) fn render_rename_input(&self) -> Option<impl IntoElement> {
        let input = self.rename_input.as_ref()?;
        Some(
            div()
                .flex_1()
                .min_w(px(0.0))
                .mr(px(RENAME_GAP))
                // A press anywhere else in the panel cancels the rename.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(input_field(input, "Rename").w_full()),
        )
    }
}
