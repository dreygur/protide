use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;
use tracing::{debug, warn};
use url::Url;

use super::error::SyncError;
use super::types::{LiveActivity, NodeId};

/// UDP port every node listens and broadcasts on unless configured
/// otherwise.
pub(crate) const DEFAULT_PORT: u16 = 42069;
/// Prefix of every live packet, so stray datagrams on the port are dropped
/// before any parsing.
const MAGIC_PREAMBLE: &[u8] = b"PROTIDE_LIVE";
/// Read buffer size of the listener thread. Datagrams larger than this are
/// truncated by `recv_from` and therefore fail to decode.
const MAX_PACKET: usize = 2048;
/// How long the reader blocks before checking whether it should stop.
const READ_TIMEOUT: Duration = Duration::from_secs(1);
/// Name of the reader thread, as debuggers and crash reports show it.
const READER_THREAD: &str = "protide-live-probe";

/// The part of `url` safe to broadcast in the clear: scheme, host, port and
/// path. Query, fragment and userinfo can carry credentials and are
/// dropped. A URL that does not parse, or has no host, is sent as nothing.
fn shareable_url(url: &str) -> String {
    let Ok(mut url) = Url::parse(url) else {
        return String::new();
    };
    if url.cannot_be_a_base() {
        return String::new();
    }
    url.set_query(None);
    url.set_fragment(None);
    // These fail only for a URL that cannot hold credentials, which then
    // has none to strip.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url.into()
}

/// Frame an activity as a wire packet: `MAGIC_PREAMBLE || JSON`.
fn encode_packet(activity: &LiveActivity) -> Result<Vec<u8>, SyncError> {
    let payload = serde_json::to_vec(activity).map_err(|source| SyncError::Encode {
        what: "live activity",
        source,
    })?;
    let mut packet = MAGIC_PREAMBLE.to_vec();
    packet.extend_from_slice(&payload);
    Ok(packet)
}

/// Parse a datagram back into a `LiveActivity`, rejecting anything that is
/// not a whole Protide live packet. Never panics on hostile input.
fn decode_packet(datagram: &[u8]) -> Option<LiveActivity> {
    let payload = datagram.strip_prefix(MAGIC_PREAMBLE)?;
    serde_json::from_slice(payload).ok()
}

/// Whether a failed read is the read timeout the reader wakes on to check
/// whether it should stop, rather than a real socket error.
fn is_timeout(e: &io::Error) -> bool {
    matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
}

/// Live activity shared over UDP broadcast on the local network.
///
/// Needs no setup: peers on the same subnet see each other's requests as
/// they finish, with no server and no account.
pub struct LiveProbe {
    socket: UdpSocket,
    /// The port bound, which is also the one broadcasts go to
    port: u16,
    node_id: NodeId,
    node_name: String,
    running: Arc<AtomicBool>,
    activity_rx: Receiver<(SocketAddr, LiveActivity)>,
    reader: Option<thread::JoinHandle<()>>,
}

impl LiveProbe {
    /// Start a live probe listening and broadcasting on `port`.
    pub fn start(node_id: NodeId, node_name: String, port: u16) -> Result<Self, SyncError> {
        let socket_err = |source| SyncError::ProbeSocket { port, source };
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).map_err(socket_err)?;
        // Port 0 asks the OS for one; keep the port actually bound.
        let port = socket.local_addr().map_err(socket_err)?.port();
        socket.set_broadcast(true).map_err(socket_err)?;
        socket
            .set_read_timeout(Some(READ_TIMEOUT))
            .map_err(socket_err)?;

        let (activity_tx, activity_rx) = mpsc::channel::<(SocketAddr, LiveActivity)>();
        let running = Arc::new(AtomicBool::new(true));
        let running_clone = running.clone();

        let reader_socket = socket.try_clone().map_err(socket_err)?;

        // Spawn a reader thread that listens for broadcasts. Our own
        // broadcasts loop back and are dropped.
        let own_id = node_id.0.clone();
        let reader = thread::Builder::new()
            .name(READER_THREAD.into())
            .spawn(move || {
                let mut buf = [0u8; MAX_PACKET];
                while running_clone.load(Ordering::Relaxed) {
                    let (len, src) = match reader_socket.recv_from(&mut buf) {
                        Ok(read) => read,
                        Err(e) => {
                            if !is_timeout(&e) {
                                debug!("[LiveProbe] Read failed: {}", e);
                            }
                            continue;
                        }
                    };
                    if let Some(activity) = decode_packet(&buf[..len])
                        && activity.node_id != own_id
                    {
                        // Fails only once the probe, the receiver, is gone.
                        let _ = activity_tx.send((src, activity));
                    }
                }
            })
            .map_err(|source| SyncError::SpawnThread {
                thread: READER_THREAD,
                source,
            })?;

        Ok(Self {
            socket,
            port,
            node_id,
            node_name,
            running,
            activity_rx,
            reader: Some(reader),
        })
    }

    /// Broadcast a live activity to all peers on the local subnet. The
    /// packet is plaintext, so the URL goes out stripped to what
    /// `shareable_url` keeps, and headers are never sent.
    pub fn broadcast(
        &self,
        request_name: &str,
        status: u16,
        time_ms: u64,
        method: &str,
        url: &str,
    ) -> Result<(), SyncError> {
        let activity = LiveActivity {
            node_id: self.node_id.0.clone(),
            node_name: self.node_name.clone(),
            request_name: request_name.to_string(),
            status,
            time_ms,
            method: method.to_string(),
            url: shareable_url(url),
        };

        let packet = encode_packet(&activity)?;
        let port = self.port;
        self.socket
            .send_to(&packet, (Ipv4Addr::BROADCAST, port))
            .map_err(|source| SyncError::Broadcast { port, source })?;
        Ok(())
    }

    /// Activities peers broadcast since the last call, with the address
    /// each came from. Never blocks.
    pub fn drain_activities(&self) -> Vec<(SocketAddr, LiveActivity)> {
        self.activity_rx.try_iter().collect()
    }
}

impl Drop for LiveProbe {
    /// Stop the reader and wait for it, so its socket is closed and the
    /// port can be bound again as soon as this returns.
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
        // An empty datagram to ourselves wakes the reader at once instead
        // of after its read timeout.
        if let Err(e) = self.socket.send_to(&[], (Ipv4Addr::LOCALHOST, self.port)) {
            debug!(
                "[LiveProbe] Wake failed, waiting for the read timeout: {}",
                e
            );
        }
        if let Some(reader) = self.reader.take()
            && reader.join().is_err()
        {
            warn!("[LiveProbe] Reader thread panicked");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    fn sample(url: &str) -> LiveActivity {
        LiveActivity {
            node_id: "node-1".into(),
            node_name: "alice".into(),
            request_name: "Get users".into(),
            status: 200,
            time_ms: 42,
            method: "GET".into(),
            url: url.into(),
        }
    }

    fn assert_same(a: &LiveActivity, b: &LiveActivity) {
        assert_eq!(a.node_id, b.node_id);
        assert_eq!(a.node_name, b.node_name);
        assert_eq!(a.request_name, b.request_name);
        assert_eq!(a.status, b.status);
        assert_eq!(a.time_ms, b.time_ms);
        assert_eq!(a.method, b.method);
        assert_eq!(a.url, b.url);
    }

    /// REGRESSION: the full request URL went out in a plaintext broadcast,
    /// query string credentials included.
    #[test]
    fn a_broadcast_url_keeps_only_scheme_host_port_and_path() {
        let cases = [
            (
                "https://api.example.com/v1/users?api_key=s3cr3t&q=1",
                "https://api.example.com/v1/users",
            ),
            (
                "https://bob:hunter2@api.example.com:8443/login",
                "https://api.example.com:8443/login",
            ),
            (
                "http://localhost:3000/cb#access_token=abc",
                "http://localhost:3000/cb",
            ),
            (
                "https://user@api.example.com/a?token=t#f",
                "https://api.example.com/a",
            ),
            ("not a url", ""),
            ("mailto:alice@example.com?subject=key", ""),
        ];
        for (url, shared) in cases {
            assert_eq!(shareable_url(url), shared, "for {url}");
        }
    }

    #[test]
    fn test_packet_roundtrip() {
        let activity = sample("https://api.example.com/users?q=1");
        let packet = encode_packet(&activity).unwrap();
        assert!(packet.starts_with(MAGIC_PREAMBLE));
        assert_same(&decode_packet(&packet).unwrap(), &activity);
    }

    /// Names and URLs beyond ASCII must survive the JSON framing intact.
    #[test]
    fn test_packet_roundtrip_unicode() {
        let mut activity = sample("https://例え.jp/パス");
        activity.node_name = "アリス 🎈".into();
        let packet = encode_packet(&activity).unwrap();
        assert_same(&decode_packet(&packet).unwrap(), &activity);
    }

    /// Anything that is not our protocol must be ignored, never decoded and
    /// never panic - this is unauthenticated data from any host on the subnet.
    #[test]
    fn test_decode_rejects_foreign_and_malformed_datagrams() {
        let cases: Vec<Vec<u8>> = vec![
            Vec::new(),                                     // empty datagram
            b"PROTIDE_LIV".to_vec(),                        // truncated preamble
            b"protide_live{}".to_vec(),                     // wrong case
            MAGIC_PREAMBLE.to_vec(),                        // preamble, no payload
            [MAGIC_PREAMBLE, b"not json"].concat(),         // preamble + garbage
            [MAGIC_PREAMBLE, b"{\"node_id\":1}"].concat(),  // wrong field type
            [MAGIC_PREAMBLE, b"{}"].concat(),               // missing every field
            [MAGIC_PREAMBLE, &[0xff, 0xfe, 0xfd]].concat(), // invalid utf-8
            [b"XX".as_slice(), MAGIC_PREAMBLE].concat(),    // preamble not at offset 0
        ];
        for case in cases {
            assert!(
                decode_packet(&case).is_none(),
                "unexpectedly decoded {:?}",
                case
            );
        }
    }

    /// A valid packet chopped at any length must fail cleanly rather than
    /// yielding a partly filled activity or panicking.
    #[test]
    fn test_decode_truncated_valid_packet_never_panics() {
        let packet = encode_packet(&sample("https://api.example.com")).unwrap();
        for len in 0..packet.len() {
            assert!(
                decode_packet(&packet[..len]).is_none(),
                "truncation to {} bytes decoded",
                len
            );
        }
        assert!(decode_packet(&packet).is_some());
    }

    /// Trailing bytes after the JSON payload are rejected, so a packet cannot
    /// be padded with data an attacker chose and still parse.
    #[test]
    fn test_decode_rejects_trailing_garbage() {
        let mut packet = encode_packet(&sample("https://api.example.com")).unwrap();
        packet.extend_from_slice(b"trailing");
        assert!(decode_packet(&packet).is_none());
    }

    /// An activity whose JSON exceeds the listener's read buffer is silently
    /// dropped by the receiver (recv_from truncates); it must not decode into
    /// a partial activity.
    #[test]
    fn test_oversized_packet_is_dropped_not_corrupted() {
        let packet = encode_packet(&sample(&"x".repeat(4096))).unwrap();
        assert!(packet.len() > MAX_PACKET);
        assert!(decode_packet(&packet[..MAX_PACKET]).is_none());
    }

    /// A port free at the time of the call.
    fn free_port() -> u16 {
        UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))
            .unwrap()
            .local_addr()
            .unwrap()
            .port()
    }

    /// REGRESSION: the reader thread kept its socket up to a read timeout
    /// after Drop, so turning sync off and on failed to bind the port.
    #[test]
    fn a_dropped_probe_frees_its_port_at_once() {
        let port = free_port();
        let probe = LiveProbe::start(NodeId::new(), "a".into(), port).unwrap();
        drop(probe);
        assert!(LiveProbe::start(NodeId::new(), "a".into(), port).is_ok());
    }

    /// A broadcast loops back to its sender; the probe must not report our
    /// own activity as a peer's.
    #[test]
    fn a_probe_ignores_its_own_packets() {
        let port = free_port();
        let me = NodeId::new();
        let probe = LiveProbe::start(me.clone(), "me".into(), port).unwrap();
        let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let to = (Ipv4Addr::LOCALHOST, port);
        let own = LiveActivity {
            node_id: me.0.clone(),
            ..sample("https://a.example")
        };
        sender.send_to(&encode_packet(&own).unwrap(), to).unwrap();
        sender
            .send_to(&encode_packet(&sample("https://b.example")).unwrap(), to)
            .unwrap();

        // Loopback keeps order, so once the peer's packet is in, ours was
        // already handled.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut seen = Vec::new();
        while !seen
            .iter()
            .any(|(_, a): &(SocketAddr, LiveActivity)| a.node_id == "node-1")
            && std::time::Instant::now() < deadline
        {
            seen.extend(probe.drain_activities());
            thread::yield_now();
        }
        let ids: Vec<_> = seen.iter().map(|(_, a)| a.node_id.as_str()).collect();
        assert_eq!(ids, ["node-1"]);
    }

    /// End to end over a loopback socket pair: the exact bytes `broadcast`
    /// puts on the wire are what the listener thread's decode path accepts,
    /// using the same buffer size. Loopback only - no broadcast, no fixed port.
    #[test]
    fn test_packet_survives_loopback_udp() {
        let listener = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        listener
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let sender = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();

        let activity = sample("https://api.example.com/loopback");
        let packet = encode_packet(&activity).unwrap();
        sender
            .send_to(&packet, listener.local_addr().unwrap())
            .unwrap();

        let mut buf = [0u8; MAX_PACKET];
        let (len, src) = listener.recv_from(&mut buf).unwrap();
        assert_eq!(src.ip(), Ipv4Addr::LOCALHOST);
        assert_same(&decode_packet(&buf[..len]).unwrap(), &activity);
    }
}
