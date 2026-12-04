//! SyncEngine method implementations — split from mod.rs to stay within the
//! 333-line file-size limit.

use super::*;

impl SyncEngine {
    /// Hand `msg` to the UI as a sync error on its next drain.
    fn report_error(&self, msg: String) {
        // The receiver lives in `self`, so this send cannot fail.
        let _ = self.event_tx.send(SyncEvent::SyncError(msg));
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

        self.event_count += 1;
        entry
    }

    /// Update an existing entry locally
    pub fn update_local_change(
        &mut self,
        id: uuid::Uuid,
        data_type: DataType,
        data: String,
    ) -> Option<types::CrdtEntry> {
        let entry = self.store.update_local(id, data_type, data)?;
        self.write_to_folder(&entry);

        #[cfg(feature = "p2p-sync")]
        self.publish_entry(&entry);

        self.event_count += 1;
        Some(entry)
    }

    /// Delete an entry locally
    pub fn delete_local_change(&mut self, id: uuid::Uuid) -> Option<types::CrdtEntry> {
        let entry = self.store.delete_local(id)?;

        if let Some(ref fs) = self.file_sync
            && let Err(e) = fs.delete_entry(&id)
        {
            self.report_error(e);
        }
        // Also write the tombstone
        self.write_to_folder(&entry);

        #[cfg(feature = "p2p-sync")]
        self.publish_entry(&entry);

        self.event_count += 1;
        Some(entry)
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

    /// Poll all backends for incoming events and drain them into the event channel.
    pub fn poll(&mut self) -> Vec<SyncEvent> {
        let mut events = Vec::new();

        // Poll file sync events
        let secret = self.config.group_secret;
        let fs_events = (self.file_sync.as_mut()).map(|fs| fs.poll_events(secret.as_ref()));
        for fs_event in fs_events.unwrap_or_default() {
            match fs_event {
                FileSyncEvent::EntryReceived(entry) => {
                    self.merge_remote_entry(entry, &mut events);
                }
                FileSyncEvent::EntryDeleted(_id) => {
                    // Re-create the entry as a tombstone via remote merge
                    // (the actual delete event will be handled when the tombstone is read)
                }
                FileSyncEvent::Error(e) => {
                    events.push(SyncEvent::SyncError(e));
                }
            }
        }

        // Poll P2P events - two-phase: read all events, then send any PAKE responses
        #[cfg(feature = "p2p-sync")]
        {
            let p2p_events: Vec<_> = self
                .p2p_sync
                .as_ref()
                .map(|p| p.poll_events())
                .unwrap_or_default();

            // (topic, serialised PakeMsgPayload) to publish after processing.
            // Only PAKE handling pushes to it.
            #[cfg(feature = "pake-auth")]
            let mut pake_resps: Vec<(String, Vec<u8>)> = Vec::new();
            #[cfg(not(feature = "pake-auth"))]
            let pake_resps: Vec<(String, Vec<u8>)> = Vec::new();

            for p2p_event in p2p_events {
                match p2p_event {
                    p2p::P2PEvent::SyncMsg(data) => {
                        self.accept_sync_msg(&data, &mut events);
                    }
                    p2p::P2PEvent::Subscribed(topic) => {
                        self.send_catch_up(&topic);
                    }
                    p2p::P2PEvent::PeerJoined(peer) => {
                        info!("[mDNS] Discovered peer: {}", peer);
                        events.push(SyncEvent::P2PDiagnostic(format!(
                            "[mDNS] Discovered peer: {}",
                            peer
                        )));
                        events.push(SyncEvent::PeerJoined(peer.to_string()));
                    }
                    p2p::P2PEvent::PeerLeft(peer) => {
                        events.push(SyncEvent::PeerLeft(peer.to_string()));
                    }
                    p2p::P2PEvent::Error(e) => {
                        events.push(SyncEvent::SyncError(e));
                    }
                    p2p::P2PEvent::LocalAddr(addr) => {
                        events.push(SyncEvent::LocalAddr(addr));
                    }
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
                    } => {
                        let kind = &payload.kind;
                        info!(
                            "[PAKE] Received '{}' from {} on topic {}",
                            kind, from, topic
                        );
                        events.push(SyncEvent::P2PDiagnostic(format!(
                            "[PAKE] Received '{}' from {} on {}",
                            kind, from, topic
                        )));
                        #[cfg(feature = "pake-auth")]
                        if let Some(resp) =
                            self.handle_pake_msg(from.to_string(), topic, payload, &mut events)
                        {
                            pake_resps.push(resp);
                        }
                        // Without pake-auth, handshake messages are silently ignored
                        #[cfg(not(feature = "pake-auth"))]
                        {
                            let _ = (from, topic, payload);
                        }
                    }
                }
            }

            // Send PAKE responses (requires mutable borrow - done after the read loop)
            for (topic, data) in pake_resps {
                if let Some(ref p2p) = self.p2p_sync {
                    p2p.publish_on_topic(&topic, data);
                }
            }
            #[cfg(feature = "pake-auth")]
            self.expire_pending_init(&mut events);
        }

        // Poll live probe events
        if let Some(ref lp) = self.live_probe {
            for (_addr, activity) in lp.drain_activities() {
                events.push(SyncEvent::LiveActivity(activity));
            }
        }

        self.event_count += events.len() as u64;
        events
    }

    /// Drain pending sync events (for the UI to consume)
    pub fn drain_events(&self) -> Vec<SyncEvent> {
        let mut events = Vec::new();
        while let Ok(evt) = self.event_rx.try_recv() {
            events.push(evt);
        }
        events
    }

    /// Initiate a PAKE handshake with a peer who published the given `code`.
    ///
    /// - Subscribes to the code's PAKE topic (derived off this thread).
    /// - Broadcasts Bob's SPAKE2 public key as an "init" message.
    /// - Stores Bob's state so it can be finished when Alice's "resp" arrives.
    ///
    /// Requires the `full-sync` feature (`p2p-sync` + `pake-auth`).
    /// Without those features this is a no-op that always returns `Ok(())`.
    pub fn initiate_handshake(&mut self, _code: &str) -> Result<(), String> {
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
                let _ = self.event_tx.send(SyncEvent::P2PDiagnostic(
                    "[PAKE] Initiation packet sent".to_string(),
                ));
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
            let secret = pake::generate_group_secret();
            self.join_group(secret);
            Some(secret)
        }
        #[cfg(not(all(feature = "p2p-sync", feature = "pake-auth")))]
        {
            None
        }
    }

    /// Perform a periodic tick - call this from a timer (e.g., every 1 second)
    pub fn tick(&mut self) -> Vec<SyncEvent> {
        self.poll()
    }
}
