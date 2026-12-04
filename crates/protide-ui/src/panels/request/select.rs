//! The request panel as a selection host: the texts its tabs show, such as
//! the GraphQL types, the tRPC procedures, the proto definition and the
//! data run results, are its
//! surfaces.

use gpui::{Context, IntoElement, ScrollHandle, SharedString};
use protide_core::execution::ws::WebSocketExecutor;

use super::super::request_types::RequestMode;
use super::RequestPanel;
use crate::components::selection::{
    Scroller, SelectionHost, TextSelection, selectable, site_of, surface_of,
};

/// Text sites, each keyed by row through `surface_of`.
pub(super) const GQL_ERROR: u8 = 0;
pub(super) const GQL_KIND: u8 = 1;
pub(super) const GQL_NAME: u8 = 2;
pub(super) const DATA_ROW: u8 = 3;
pub(super) const DATA_STATUS: u8 = 4;
pub(super) const DATA_RESULT: u8 = 5;
pub(super) const PG_KIND: u8 = 6;
pub(super) const PG_NAME: u8 = 7;
pub(super) const PG_STATUS: u8 = 8;
pub(super) const PG_ELAPSED: u8 = 9;
pub(super) const PG_SCHEMA_ERROR: u8 = 10;
pub(super) const PG_LEAF: u8 = 11;
pub(super) const PG_GROUP: u8 = 12;
pub(super) const GRPC_PROTO: u8 = 13;
pub(super) const DATA_ERROR: u8 = 14;

/// What the panel's texts select through, and the scrolls a drag past
/// their edge moves.
pub(super) struct TextSurfaces {
    pub(super) selection: TextSelection,
    pub(super) tab_scroll: ScrollHandle,
    pub(super) gql_types_scroll: ScrollHandle,
    pub(super) pg_procs_scroll: ScrollHandle,
    pub(super) proto_scroll: ScrollHandle,
}

impl TextSurfaces {
    pub(super) fn new(cx: &mut gpui::App) -> Self {
        Self {
            selection: TextSelection::new(None, cx),
            tab_scroll: ScrollHandle::new(),
            gql_types_scroll: ScrollHandle::new(),
            pg_procs_scroll: ScrollHandle::new(),
            proto_scroll: ScrollHandle::new(),
        }
    }
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// The tRPC playground fills the tab without scrolling it.
    pub(super) fn shows_playground(&self) -> bool {
        self.request_mode == RequestMode::Trpc && self.active_tab == 0
    }

    /// `value` as row `row` of text site `site`, selectable.
    pub(super) fn text<T: Into<SharedString>>(
        &self,
        site: u8,
        row: usize,
        value: T,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<E, T> {
        selectable(&self.texts.selection, surface_of(site, row), value, cx)
    }
}

impl<E: WebSocketExecutor> SelectionHost for RequestPanel<E> {
    fn text_selection(&self) -> &TextSelection {
        &self.texts.selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.texts.selection
    }

    fn scroller(&self, surface: usize) -> Scroller {
        match site_of(surface) {
            GQL_KIND | GQL_NAME => Scroller::Div(self.texts.gql_types_scroll.clone()),
            PG_LEAF | PG_GROUP => Scroller::Div(self.texts.pg_procs_scroll.clone()),
            GRPC_PROTO => Scroller::Div(self.texts.proto_scroll.clone()),
            _ if self.shows_playground() => Scroller::None,
            _ => Scroller::Div(self.texts.tab_scroll.clone()),
        }
    }
}
