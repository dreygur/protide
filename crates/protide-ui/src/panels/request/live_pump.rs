//! The loop that carries a live connection's events (WebSocket, Socket.IO)
//! from its thread into the panel, so both protocols share one.

use super::*;
use crate::components::message_log::{cut_at_close, spawn_batches, yield_now};
use gpui::Context;
use std::sync::mpsc;

/// Puts one batch of events into the panel.
pub(super) type ApplyBatch<T, P> = Box<dyn Fn(&mut P, Vec<T>, &mut Context<P>)>;

/// How a live connection's events reach the panel.
pub(super) struct Pump<T, P> {
    /// Whether an event ends the connection.
    pub is_close: fn(&T) -> bool,
    /// The connection generation now; a batch from an older one is dropped.
    pub generation: fn(&P) -> u64,
    pub apply: ApplyBatch<T, P>,
    /// Runs when the events stop without a close event.
    pub on_end: fn(&mut P, &mut Context<P>),
}

/// Hand `command` to a live connection's thread. A send fails only once that
/// thread has ended, so the command has nowhere to go; it is logged, not lost
/// without a trace.
pub(super) fn send_command<T>(tx: &mpsc::Sender<T>, command: T) {
    if tx.send(command).is_err() {
        tracing::warn!("The live connection has ended; a command was dropped");
    }
}

impl RequestPanel {
    /// Feed `events` to the panel in batches until the connection closes.
    /// Batches are cut after a close event, and each yields so a frame can
    /// draw between them.
    pub(super) fn pump_events<T: Send + 'static>(
        &mut self,
        events: mpsc::Receiver<T>,
        pump: Pump<T, Self>,
        cx: &mut Context<Self>,
    ) {
        let my_generation = (pump.generation)(self);
        let batches = spawn_batches(events);
        cx.spawn(
            async move |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                let current = |this: &Self| (pump.generation)(this) == my_generation;
                while let Ok(mut batch) = batches.recv().await {
                    let closed = cut_at_close(&mut batch, pump.is_close);
                    cx.update(|cx| {
                        let _ = this.update(cx, |this, cx| {
                            if current(this) {
                                (pump.apply)(this, batch, cx);
                            }
                        });
                    });
                    if closed {
                        break;
                    }
                    yield_now().await;
                }
                cx.update(|cx| {
                    let _ = this.update(cx, |this, cx| {
                        if current(this) {
                            (pump.on_end)(this, cx);
                        }
                    });
                });
            },
        )
        .detach();
    }
}
