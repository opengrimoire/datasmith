//! Stops the work cleanly when a person presses Ctrl+C or the system asks the program to end.

use crate::job::Stop;
use std::sync::Arc;

/// Listens in the background. The first request stops the work soon, so that the destination stays as it was or gets
/// the complete result. A second request ends the program at once.
pub fn listen(stop: &Arc<Stop>) {
    let stop = Arc::clone(stop);
    let listener = std::thread::Builder::new().name("signals".to_owned());
    // Without the listener, the system ends the program in its usual way.
    let _ = listener.spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build();
        if let Ok(runtime) = runtime {
            runtime.block_on(requests(&stop));
        }
    });
}

fn asked(stop: &Stop) {
    if stop.now() {
        std::process::exit(i32::from(crate::output::Exit::Failed.code()));
    }
}

#[cfg(unix)]
async fn requests(stop: &Stop) {
    use std::task::Poll;
    use tokio::signal::unix::{SignalKind, signal};
    let (Ok(mut interrupt), Ok(mut terminate)) = (
        signal(SignalKind::interrupt()),
        signal(SignalKind::terminate()),
    ) else {
        return;
    };
    loop {
        let next = std::future::poll_fn(|context| {
            let interrupted = interrupt.poll_recv(context).is_ready();
            let terminated = terminate.poll_recv(context).is_ready();
            if interrupted || terminated {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        });
        next.await;
        asked(stop);
    }
}

#[cfg(not(unix))]
async fn requests(stop: &Stop) {
    while tokio::signal::ctrl_c().await.is_ok() {
        asked(stop);
    }
}
