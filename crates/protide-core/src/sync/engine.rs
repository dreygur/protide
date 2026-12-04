//! SyncEngine methods, split from mod.rs to keep each file within the line
//! budget.

use std::sync::Arc;

use super::*;

impl SyncEngine {
    /// Queue `event` for the UI's next drain.
    pub(super) fn send(&self, event: SyncEvent) {
        // The receiver lives in `self`, so this send cannot fail.
        let _ = self.event_tx.send(event);
    }

    /// Hand `error` to the UI as a sync error on its next drain.
    pub(super) fn report_error(&self, error: SyncError) {
        tracing::warn!("[Sync] {}", error);
        self.send(SyncEvent::SyncError(Arc::new(error)));
    }

    /// Write `entry` to the sync folder, sealed under our group key. A node
    /// without a group writes nothing there.
    fn write_to_folder(&self, entry: &types::CrdtEntry) {
        if let Some(ref fs) = self.file_sync
            && let Err(e) = fs.write_entry(self.config.group_secret.as_ref(), entry)
        {
            self.report_error(e);
        }
    }

    /// Apply a local change to the CRDT store and propagate to all backends.
    pub fn apply_local_change(&mut self, data_type: DataType, data: String) -> types::CrdtEntry {
        let entry = self.store.apply_local(data_type, data);
        self.write_to_folder(&entry);

        #[cfg(feature = "p2p-sync")]
        self.publish_entry(&entry);
        entry
    }

    /// Write a new local version of entry `id` and propagate it to all
    /// backends.
    pub fn update_local_change(
        &mut self,
        id: uuid::Uuid,
        data_type: DataType,
        data: String,
    ) -> types::CrdtEntry {
        let entry = self.store.update_local(id, data_type, data);
        self.write_to_folder(&entry);

        #[cfg(feature = "p2p-sync")]
        self.publish_entry(&entry);
        entry
    }

    /// Delete entry `id` locally and propagate the tombstone.
    pub fn delete_local_change(&mut self, id: uuid::Uuid) -> types::CrdtEntry {
        let entry = self.store.delete_local(id);

        if let Some(ref fs) = self.file_sync
            && let Err(e) = fs.delete_entry(&id)
        {
            self.report_error(e);
        }
        // Also write the tombstone
        self.write_to_folder(&entry);

        #[cfg(feature = "p2p-sync")]
        self.publish_entry(&entry);
        entry
    }

    /// Tell LAN peers about a finished request: call once per response.
    /// The URL goes out stripped of query, fragment and credentials; a
    /// send failure arrives as a `SyncError` on the next drain.
    pub fn broadcast_live_activity(
        &self,
        request_name: &str,
        status: u16,
        time_ms: u64,
        method: &str,
        url: &str,
    ) {
        if let Some(ref lp) = self.live_probe
            && let Err(e) = lp.broadcast(request_name, status, time_ms, method, url)
        {
            self.report_error(e);
        }
    }

    /// Merge an entry from a peer and report it when it is newer than ours.
    pub(super) fn merge_remote_entry(
        &mut self,
        entry: types::CrdtEntry,
        events: &mut Vec<SyncEvent>,
    ) {
        if let MergeResult::Accepted(_) = self.store.merge_remote(entry.clone()) {
            push_entry_event(entry, events);
        }
    }

    /// Log a handshake message and handle it. Returns the reply to publish,
    /// if any; without pake-auth there is none.
    #[cfg(feature = "p2p-sync")]
    fn on_pake_msg(
        &mut self,
        from: libp2p::PeerId,
        topic: String,
        payload: p2p::PakeMsgPayload,
        events: &mut Vec<SyncEvent>,
    ) -> Option<(String, Vec<u8>)> {
        let kind = &payload.kind;
        info!(
            "[PAKE] Received '{}' from {} on topic {}",
            kind, from, topic
        );
        let note = format!("[PAKE] Received '{}' from {} on {}", kind, from, topic);
        events.push(SyncEvent::P2PDiagnostic(note));
        #[cfg(feature = "pake-auth")]
        {
            self.handle_pake_msg(from.to_string(), topic, payload, events)
        }
        #[cfg(not(feature = "pake-auth"))]
        {
            let _ = (from, topic, payload);
            None
        }
    }

    /// Act on one P2P event. Returns a handshake reply to publish, if any.
    #[cfg(feature = "p2p-sync")]
    fn on_p2p_event(
        &mut self,
        event: p2p::P2PEvent,
        events: &mut Vec<SyncEvent>,
    ) -> Option<(String, Vec<u8>)> {
        match event {
            p2p::P2PEvent::SyncMsg(data) => self.accept_sync_msg(&data, events),
            p2p::P2PEvent::Subscribed(topic) => self.send_catch_up(&topic),
            p2p::P2PEvent::PeerJoined(peer) => {
                info!("[mDNS] Discovered peer: {}", peer);
                let note = format!("[mDNS] Discovered peer: {}", peer);
                events.push(SyncEvent::P2PDiagnostic(note));
                events.push(SyncEvent::PeerJoined(peer.to_string()));
            }
            p2p::P2PEvent::PeerLeft(peer) => events.push(SyncEvent::PeerLeft(peer.to_string())),
            p2p::P2PEvent::Error(e) => events.push(SyncEvent::SyncError(Arc::new(e))),
            p2p::P2PEvent::LocalAddr(addr) => events.push(SyncEvent::LocalAddr(addr)),
            p2p::P2PEvent::PakeTopic { code, topic } => {
                #[cfg(feature = "pake-auth")]
                self.accept_pake_topic(code, topic);
                #[cfg(not(feature = "pake-auth"))]
                {
                    let _ = (code, topic);
                }
            }
            p2p::P2PEvent::PakeMsg {
                from,
                topic,
                payload,
            } => return self.on_pake_msg(from, topic, payload, events),
        }
        None
    }

    /// Handle every P2P event since the last tick, then publish the
    /// handshake replies they called for and expire a stale handshake.
    #[cfg(feature = "p2p-sync")]
    fn poll_p2p(&mut self, events: &mut Vec<SyncEvent>) {
        let incoming = (self.p2p_sync.as_ref()).map(|p| p.poll_events());
        let replies: Vec<_> = (incoming.unwrap_or_default().into_iter())
            .filter_map(|event| self.on_p2p_event(event, events))
            .collect();
        if let Some(ref p2p) = self.p2p_sync {
            for (topic, data) in replies {
                p2p.publish_on_topic(&topic, data);
            }
        }
        #[cfg(feature = "pake-auth")]
        self.expire_pending_init(events);
    }

    /// Poll every backend for what arrived since the last call. Call it
    /// from a timer, about once a second.
    pub fn tick(&mut self) -> Vec<SyncEvent> {
        let mut events = Vec::new();

        // A deleted entry arrives as a tombstone file, so changed files are
        // all the folder ever reports.
        let secret = self.config.group_secret;
        let changed = (self.file_sync.as_mut()).map(|fs| fs.poll_changed(secret.as_ref()));
        for entry in changed.unwrap_or_default() {
            self.merge_remote_entry(entry, &mut events);
        }

        #[cfg(feature = "p2p-sync")]
        self.poll_p2p(&mut events);

        if let Some(ref lp) = self.live_probe {
            for (_addr, activity) in lp.drain_activities() {
                events.push(SyncEvent::LiveActivity(activity));
            }
        }
        events
    }

    /// Events queued outside `tick` (backend startup, write failures),
    /// for the UI to consume. Never blocks.
    pub fn drain_events(&self) -> Vec<SyncEvent> {
        self.event_rx.try_iter().collect()
    }

    /// Initiate a PAKE handshake with a peer who published the given `code`.
    ///
    /// - Subscribes to the code's PAKE topic (derived off this thread).
    /// - Broadcasts Bob's SPAKE2 public key as an "init" message.
    /// - Stores Bob's state so it can be finished when Alice's "resp" arrives.
    ///
    /// Requires the `full-sync` feature (`p2p-sync` and `pake-auth`).
    /// Without those features this does nothing and returns `Ok(())`.
    pub fn initiate_handshake(&mut self, _code: &str) -> Result<(), SyncError> {
        #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
        {
            let code = &pake::normalize_pairing_code(_code);
            // The code is the PAKE password: never log it.
            info!("[PAKE] initiate_handshake called");
            let data = self.start_handshake(code)?;
            if let Some(ref p2p) = self.p2p_sync {
                p2p.publish_on_pake_topic(code, data);
                info!(
                    "[PAKE] Init packet published on a hashed PAKE topic (code not sent over the wire)"
                );
                let note = "[PAKE] Initiation packet sent".to_string();
                self.send(SyncEvent::P2PDiagnostic(note));
            }
        }
        Ok(())
    }

    /// Answer pairing requests for our shown code only while `_on`. The UI
    /// passes whether the pairing window showing the code is open; closing
    /// it drops every pending session, and opening it again lifts a pause
    /// after repeated forced rotations.
    pub fn set_accepting_pairing(&mut self, _on: bool) {
        #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
        if !_on {
            self.pending_responders.clear();
        } else if !self.accepting_pairing {
            self.forced_rotations = 0;
        }
        #[cfg(feature = "pake-auth")]
        {
            self.accepting_pairing = _on;
        }
    }

    /// Belong to the group of `secret` and move CRDT sync to its topic, so
    /// every member hears the others' entries.
    #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
    pub(crate) fn join_group(&mut self, secret: GroupSecret) {
        self.config.group_secret = Some(secret);
        if let Some(ref p2p) = self.p2p_sync {
            p2p.set_sync_topic(self.sync_topic());
        }
    }

    /// Leave the current group for a new one of our own, so peers paired
    /// before stay on the old topic and must pair again. Handshakes in
    /// flight are abandoned and the code replaced. Returns the new secret
    /// for the caller to persist, or `None` without `full-sync`.
    pub fn reset_group(&mut self) -> Option<GroupSecret> {
        #[cfg(all(feature = "p2p-sync", feature = "pake-auth"))]
        {
            self.abandon_handshakes();
            let secret = pairing_code::generate_group_secret();
            self.join_group(secret);
            Some(secret)
        }
        #[cfg(not(all(feature = "p2p-sync", feature = "pake-auth")))]
        {
            None
        }
    }
}
