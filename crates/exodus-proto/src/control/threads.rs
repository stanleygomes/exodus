//! Helper threads for blocking I/O.

use std::future::Future;
use std::thread;

use crate::error::{Error, Result};

/// Spawns a named thread; a spawn failure is logged (nothing else can be done).
pub(crate) fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> bool {
    let res = thread::Builder::new().name(name.to_owned()).spawn(f);
    if let Err(e) = &res {
        tracing::error!(error = %e, thread = name, "could not spawn I/O thread");
    }
    res.is_ok()
}

/// Runs blocking work on a helper thread and awaits it from any executor.
pub(crate) fn run_off_thread<T: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> impl Future<Output = Result<T>> + Send + 'static {
    let (tx, rx) = async_channel::bounded(1);
    spawn("rex-connect", move || {
        let _ = tx.try_send(f());
    });
    async move { rx.recv().await.map_err(|_| Error::Disconnected)? }
}
