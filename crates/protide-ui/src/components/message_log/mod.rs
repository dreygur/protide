//! The live message log the WebSocket and Socket.IO panels share: a ring
//! buffer of entries shown as a virtualized list of foldable cards. A panel
//! supplies only what its entries look like, through `LogEntry`.

mod card;
mod header;
mod intake;
mod json;
mod select;
#[cfg(test)]
mod tests;

use std::collections::{HashSet, VecDeque};

use gpui::{
    Context, FollowMode, IntoElement, ListAlignment, ListState, Render, Styled, Window, list,
    prelude::*, px,
};
use protide_core::execution::ring_buffer::RingBuffer;

use crate::components::icons::ICON_INBOX;
use crate::components::selection::{TextSelection, selection_root};
use crate::components::ui_kit::empty_state;
use crate::theme::space;

pub(crate) use header::{HeaderItem, Tint, direction_label, meta_label};
pub(crate) use intake::{cut_at_close, spawn_batches, yield_now};
#[cfg(test)]
pub(crate) use json::Body;
use json::JsonCache;
use select::{Part, seq_of, surface};

/// Pixels of rows laid out beyond the viewport, so scrolling does not pop
/// rows in.
const LIST_OVERDRAW: f32 = 2048.0;

/// What differs between the entries of one log and another.
pub(crate) trait LogEntry: 'static {
    /// What an empty log says.
    const EMPTY: &'static str;
    /// What a log says when the filter hides every entry.
    const NO_MATCH: &'static str = "Nothing matches the filter.";
    /// The text a card shows, previews when folded, and parses as JSON.
    fn body(&self) -> &str;
    /// Header items between the fold chevron and the folded preview.
    fn header(&self) -> Vec<HeaderItem>;
    /// The hue a sent or ack card is tinted with; `None` for a plain
    /// received one. `card::card_bg` turns it into the card's colour.
    fn card_tint(&self) -> Option<Tint>;
    /// Whether the log filter `filter` shows this entry.
    fn matches(&self, _filter: &str) -> bool {
        true
    }
}

pub(crate) struct MessageLog<T> {
    /// Leads every element id and debug selector, so two logs never clash.
    prefix: &'static str,
    pub(crate) entries: RingBuffer<T>,
    /// Seqs (see `RingBuffer::iter_seq`) of the entries the filter shows, in
    /// order: list row `i` is `shown[i]`.
    shown: VecDeque<usize>,
    filter: String,
    pub(crate) list: ListState,
    /// Seqs of folded cards.
    pub(crate) folded: HashSet<usize>,
    /// Seqs of entries that report a failure, drawn as error cards.
    errors: HashSet<usize>,
    pub(crate) json: JsonCache,
    /// Over every message's header and body, each a surface (see `select`).
    selection: TextSelection,
}

impl<T: LogEntry> MessageLog<T> {
    pub(crate) fn new(prefix: &'static str, cx: &mut Context<Self>) -> Self {
        let list = ListState::new(0, ListAlignment::Bottom, px(LIST_OVERDRAW));
        list.set_follow_mode(FollowMode::Tail);
        Self {
            prefix,
            entries: RingBuffer::default(),
            shown: VecDeque::new(),
            filter: String::new(),
            list,
            folded: HashSet::new(),
            errors: HashSet::new(),
            json: JsonCache::new(),
            selection: TextSelection::new(None, cx),
        }
    }

    /// Pushes `items` and mirrors the ring buffer's evictions and the
    /// matching appends in the list, so rows keep matching `shown`.
    pub(crate) fn push(&mut self, items: Vec<T>, cx: &mut Context<Self>) {
        if items.is_empty() {
            return;
        }
        let old_first = self.entries.first_seq();
        let old_end = old_first + self.entries.len();
        for item in items {
            self.entries.push(item);
        }

        let first = self.entries.first_seq();
        let mut evicted = 0;
        while self.shown.front().is_some_and(|seq| *seq < first) {
            self.shown.pop_front();
            evicted += 1;
        }
        if first > old_first {
            self.folded.retain(|seq| *seq >= first);
            self.errors.retain(|seq| *seq >= first);
            self.json.retain(|seq, _| *seq >= first);
            self.selection
                .retain_surfaces(|surface| seq_of(surface) >= first);
        }
        let kept = self.shown.len();
        let filter = &self.filter;
        self.shown.extend(
            self.entries
                .iter_seq_from(old_end)
                .filter(|(_, entry)| entry.matches(filter))
                .map(|(seq, _)| seq),
        );

        self.list.splice(0..evicted, 0);
        self.list.splice(kept..kept, self.shown.len() - kept);
        cx.notify();
    }

    /// Pushes `item` as an error card: its body reads as a failure.
    pub(crate) fn push_error(&mut self, item: T, cx: &mut Context<Self>) {
        self.push(vec![item], cx);
        let last = self.entries.first_seq() + self.entries.len() - 1;
        self.errors.insert(last);
    }

    pub(crate) fn clear(&mut self, cx: &mut Context<Self>) {
        self.entries.clear();
        self.shown.clear();
        self.folded.clear();
        self.errors.clear();
        self.json.clear();
        self.selection.retain_surfaces(|_| false);
        self.list.reset(0);
        cx.notify();
    }

    /// Shows only the entries `filter` matches, the list starting over.
    pub(crate) fn set_filter(&mut self, filter: &str, cx: &mut Context<Self>) {
        if self.filter == filter {
            return;
        }
        self.filter = filter.to_string();
        let filter = &self.filter;
        self.shown = self
            .entries
            .iter_seq()
            .filter(|(_, entry)| entry.matches(filter))
            .map(|(seq, _)| seq)
            .collect();
        self.list.reset(self.shown.len());
        cx.notify();
    }

    /// A fold takes the body's lines away, and the selection on them.
    fn toggle_card(&mut self, seq: usize, cx: &mut Context<Self>) {
        if !self.folded.remove(&seq) {
            self.folded.insert(seq);
            let body = surface(seq, Part::Body);
            self.selection.retain_surfaces(|surface| surface != body);
        }
        cx.notify();
    }
}

impl<T: LogEntry> Render for MessageLog<T> {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shown.is_empty() {
            let text = if self.entries.is_empty() {
                T::EMPTY
            } else {
                T::NO_MATCH
            };
            return empty_state(ICON_INBOX, "", text, None, cx).into_any_element();
        }
        selection_root(&self.selection, cx)
            .size_full()
            .child(
                list(
                    self.list.clone(),
                    cx.processor(|log, ix, _, cx| log.render_row(ix, cx)),
                )
                .size_full()
                .px(px(space::XL))
                .py(px(space::LG)),
            )
            .into_any_element()
    }
}
