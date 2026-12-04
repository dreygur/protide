//! The send shortcut, shared by the URL bar's send button.

use gpui::Context;

use super::super::request_types::{RequestMode, SioConnectionState, WsConnectionState};
use super::RequestPanel;
use super::script_trust::PRE_SCRIPT;
use protide_core::execution::ws::WebSocketExecutor;

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// Sends in the current mode. A WebSocket or Socket.IO connection is
    /// opened when down and sends the composed message once live, so the
    /// shortcut never drops a session the way the button's disconnect does.
    pub(crate) fn send_or_connect(&mut self, cx: &mut Context<Self>) {
        if self.is_loading() {
            return;
        }
        match self.request_mode {
            RequestMode::Http | RequestMode::GraphQL => self.send_request(cx),
            RequestMode::WebSocket => match self.ws_state {
                WsConnectionState::Connecting => {}
                WsConnectionState::Connected => self.send_websocket_message(cx),
                // Only a script that will run needs trust first.
                _ if self.ws_on_message_script(cx).is_empty() => self.connect_websocket(cx),
                _ => self.run_trusted(PRE_SCRIPT, Self::connect_websocket, cx),
            },
            RequestMode::SocketIo => match self.sio_state {
                SioConnectionState::Connecting => {}
                SioConnectionState::Connected => self.emit_socketio_event(cx),
                SioConnectionState::Disconnected | SioConnectionState::Error => {
                    self.connect_socketio(cx)
                }
            },
            RequestMode::Grpc => self.send_grpc_request(cx),
            RequestMode::Trpc => self.send_trpc(cx),
        }
    }
}
