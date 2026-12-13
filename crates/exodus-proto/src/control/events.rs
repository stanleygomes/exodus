//! Bounded delivery of control events to the consumer.

use async_channel::{Sender, TrySendError};

use super::ControlEvent;
use super::wire::SeqTracker;
use crate::event::EventMsg;

/// Events buffered for a consumer that is slow to drain.
pub(super) const EVENT_CAPACITY: usize = 4096;

/// Producer side of the event channel: tracks `seq` gaps and never blocks.
///
/// When the consumer falls behind and the channel is full, events are dropped
/// (and counted). As soon as there is room again the next thing delivered is
/// [`ControlEvent::Overflow`], so the consumer knows to re-sync.
pub(super) struct EventSink {
    tx: Sender<ControlEvent>,
    seq: SeqTracker,
    dropped: u64,
}

impl EventSink {
    pub(super) fn new(tx: Sender<ControlEvent>) -> Self {
        Self {
            tx,
            seq: SeqTracker::default(),
            dropped: 0,
        }
    }

    /// Delivers a server event, preceded by a `Gap` if `seq` jumped.
    pub(super) fn event(&mut self, ev: EventMsg) {
        if let Some(gap) = self.seq.observe(ev.seq) {
            tracing::warn!(?gap, "control event seq gap");
            self.push(ControlEvent::Gap(gap));
        }
        self.push(ControlEvent::Event(ev));
    }

    /// Delivers the final event and closes the channel.
    pub(super) fn finish(&mut self, last: ControlEvent) {
        self.push(last);
        self.tx.close();
    }

    fn push(&mut self, ev: ControlEvent) {
        if self.dropped > 0 && self.tx.try_send(self.overflow()).is_ok() {
            self.dropped = 0;
        }
        if self.dropped > 0 {
            self.dropped += 1;
            return;
        }
        match self.tx.try_send(ev) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                tracing::warn!("control event channel full; dropping events");
                self.dropped = 1;
            }
            Err(TrySendError::Closed(_)) => {}
        }
    }

    fn overflow(&self) -> ControlEvent {
        ControlEvent::Overflow {
            dropped: self.dropped,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::wire::SeqGap;

    fn gap(n: u64) -> ControlEvent {
        ControlEvent::Gap(SeqGap {
            expected: n,
            got: n + 1,
        })
    }

    #[test]
    fn full_channel_drops_then_reports_overflow_in_order() {
        let (tx, rx) = async_channel::bounded(2);
        let mut sink = EventSink::new(tx);
        sink.push(gap(1));
        sink.push(gap(2));
        sink.push(gap(3));
        sink.push(gap(4));
        assert_eq!(rx.try_recv(), Ok(gap(1)));
        // Room again: the next push reports the loss before anything new.
        sink.push(gap(5));
        assert_eq!(rx.try_recv(), Ok(gap(2)));
        assert_eq!(rx.try_recv(), Ok(ControlEvent::Overflow { dropped: 2 }));
        assert!(rx.try_recv().is_err());
        // Event 5 found the channel full again and is counted as lost.
        sink.push(gap(6));
        assert_eq!(rx.try_recv(), Ok(ControlEvent::Overflow { dropped: 1 }));
        assert_eq!(rx.try_recv(), Ok(gap(6)));
    }

    #[test]
    fn sender_never_blocks_with_no_consumer() {
        let (tx, rx) = async_channel::bounded(EVENT_CAPACITY);
        let mut sink = EventSink::new(tx);
        for n in 0..(EVENT_CAPACITY as u64 * 2) {
            sink.push(gap(n));
        }
        assert_eq!(rx.len(), EVENT_CAPACITY);
    }
}
