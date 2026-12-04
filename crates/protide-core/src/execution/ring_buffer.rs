//! The bounded message history behind the WebSocket and Socket.IO logs.

use std::collections::VecDeque;

/// Entries a buffer made with `Default` holds.
const DEFAULT_CAPACITY: usize = 1_000;

/// Bounded ring buffer for message history.
/// Oldest entries are evicted when `cap` is exceeded, preventing unbounded growth.
#[derive(Clone)]
pub struct RingBuffer<T> {
    buf: VecDeque<T>,
    cap: usize,
    /// Sequence number of the front entry; grows on eviction and `clear`.
    first_seq: usize,
}

impl<T> RingBuffer<T> {
    /// An empty buffer holding at most `cap` entries; 0 keeps none.
    pub fn new(cap: usize) -> Self {
        Self {
            buf: VecDeque::with_capacity(cap),
            cap,
            first_seq: 0,
        }
    }

    /// Append `item`, evicting the oldest entry when full. The item still
    /// takes a sequence number when the capacity is 0.
    pub fn push(&mut self, item: T) {
        if self.cap == 0 {
            self.first_seq += 1;
            return;
        }
        if self.buf.len() >= self.cap {
            self.buf.pop_front();
            self.first_seq += 1;
        }
        self.buf.push_back(item);
    }

    /// Drop every entry; sequence numbers carry on, never reused.
    pub fn clear(&mut self) {
        self.first_seq += self.buf.len();
        self.buf.clear();
    }

    /// Whether no entry is held.
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }

    /// Entries held now.
    pub fn len(&self) -> usize {
        self.buf.len()
    }

    /// Entries from oldest to newest.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.buf.iter()
    }

    /// Entries paired with a sequence number that never changes for an entry
    /// and is never reused, so it can key per entry UI state across evictions.
    pub fn iter_seq(&self) -> impl Iterator<Item = (usize, &T)> {
        (self.first_seq..).zip(self.buf.iter())
    }

    /// Sequence number of the oldest entry, or of the next one when empty.
    pub fn first_seq(&self) -> usize {
        self.first_seq
    }

    /// The entry with sequence number `seq`, if it is still held.
    pub fn get_seq(&self, seq: usize) -> Option<&T> {
        self.buf.get(seq.checked_sub(self.first_seq)?)
    }

    /// `iter_seq` from `seq` on, reached without walking the entries before it.
    pub fn iter_seq_from(&self, seq: usize) -> impl Iterator<Item = (usize, &T)> {
        let skip = seq.saturating_sub(self.first_seq).min(self.buf.len());
        (self.first_seq + skip..).zip(self.buf.range(skip..))
    }

    /// Maximum entries this buffer will hold.
    pub fn capacity(&self) -> usize {
        self.cap
    }
}

impl<T> Default for RingBuffer<T> {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn filled(cap: usize, items: &[&'static str]) -> RingBuffer<&'static str> {
        let mut rb = RingBuffer::new(cap);
        for item in items {
            rb.push(*item);
        }
        rb
    }

    #[test]
    fn evicts_oldest() {
        let rb = filled(3, &["0", "1", "2", "3", "4"]);
        assert_eq!(rb.len(), 3);
        assert_eq!(rb.iter().copied().collect::<Vec<_>>(), ["2", "3", "4"]);
    }

    #[test]
    fn sequence_numbers_survive_eviction_and_clear_without_reuse() {
        let seqs = |rb: &RingBuffer<&str>| rb.iter_seq().map(|(s, _)| s).collect::<Vec<_>>();
        let mut rb = filled(2, &["a", "b", "c"]);
        assert_eq!(seqs(&rb), [1, 2]);
        rb.clear();
        assert!(seqs(&rb).is_empty());
        rb.push("d");
        assert_eq!(seqs(&rb), [3]);
    }

    #[test]
    fn entries_are_reached_by_sequence_number() {
        let rb = filled(2, &["a", "b", "c"]);
        assert_eq!(rb.first_seq(), 1);
        assert_eq!(rb.get_seq(0), None);
        assert_eq!(rb.get_seq(2), Some(&"c"));
        assert_eq!(rb.get_seq(3), None);
        let from = |seq| rb.iter_seq_from(seq).collect::<Vec<_>>();
        assert_eq!(from(0), [(1, &"b"), (2, &"c")]);
        assert_eq!(from(2), [(2, &"c")]);
        assert!(from(9).is_empty());
    }

    /// REGRESSION: a zero capacity buffer still kept one entry.
    #[test]
    fn a_zero_capacity_buffer_holds_nothing() {
        let rb = filled(0, &["a", "b"]);
        assert!(rb.is_empty());
        assert_eq!(rb.first_seq(), 2);
    }

    #[test]
    fn clone_is_independent() {
        let rb = filled(4, &["hello"]);
        let mut rb2 = rb.clone();
        rb2.clear();
        assert_eq!(rb.len(), 1);
        assert_eq!(rb2.len(), 0);
    }

    #[test]
    fn new_buffer_is_empty() {
        let rb = RingBuffer::<u8>::new(10);
        assert!(rb.is_empty());
        assert_eq!(rb.len(), 0);
    }
}
