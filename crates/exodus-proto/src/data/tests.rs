//! Unit tests for the stream's shutdown paths (no server needed).

use std::io::{self, Write};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::*;

/// A writer stuck as if the socket buffer were full, until released.
struct StuckWriter(mpsc::Receiver<()>);

impl Write for StuckWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let _ = self.0.recv();
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn bare_stream(writer: Box<dyn Write + Send>, closer: Closer) -> DataStream {
    let (tx, rx) = async_channel::bounded(CHANNEL_CAPACITY);
    let ctl = Arc::new(Ctl {
        events_tx: tx,
        writer: Mutex::new(Some(writer)),
        closer: Mutex::new(Some(closer)),
        stop: AtomicBool::new(false),
        consumed: AtomicU64::new(0),
        resumes: AtomicU64::new(0),
        end: Mutex::new(None),
    });
    DataStream { events: rx, ctl }
}

#[test]
fn close_does_not_wait_for_a_blocked_writer() {
    let (release, stuck) = mpsc::channel();
    let (closed_tx, closed_rx) = mpsc::channel();
    let closer = Closer::new(move || {
        let _ = closed_tx.send(());
    });
    let stream = bare_stream(Box::new(StuckWriter(stuck)), closer);
    // A pong holds the writer lock while the socket buffer is full.
    let ctl = Arc::clone(&stream.ctl);
    let pong = std::thread::spawn(move || pong(&ctl, b"x"));
    std::thread::sleep(Duration::from_millis(100));
    let started = Instant::now();
    drop(stream);
    assert!(started.elapsed() < Duration::from_millis(500));
    // The socket is still shut down even though the close frame was skipped.
    assert!(closed_rx.recv_timeout(Duration::from_secs(5)).is_ok());
    drop(release);
    let _ = pong.join();
}

#[test]
fn install_after_stop_closes_the_new_connection() {
    let (closed_tx, closed_rx) = mpsc::channel();
    let stream = bare_stream(Box::new(io::sink()), Closer::new(|| {}));
    stream.ctl.stop.store(true, Ordering::SeqCst);
    let conn_closer = Closer::new(move || {
        let _ = closed_tx.send(());
    });
    let conn = WsConn {
        reader: FrameReader::new(
            std::io::BufReader::new(Box::new(io::empty())),
            MAX_DATA_MESSAGE,
        ),
        writer: Box::new(io::sink()),
        closer: conn_closer,
    };
    assert!(install(&stream.ctl, conn).is_none());
    assert!(closed_rx.try_recv().is_ok());
}
