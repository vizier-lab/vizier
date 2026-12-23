//! A thread that owns what an accessibility interface needs kept in one place, and does one
//! thing at a time for whoever asks.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use super::{Result, Trouble};

type Job<S> = Box<dyn FnOnce(&mut S) + Send>;

pub struct Worker<S>(mpsc::Sender<Job<S>>);

/// Longer than any interface's own limit; a program that hangs must not hang the agent.
const LIMIT: Duration = Duration::from_secs(20);

impl<S: 'static> Worker<S> {
    /// `start` runs on the new thread, so what it makes need not be `Send`.
    pub fn new(name: &str, start: impl FnOnce() -> S + Send + 'static) -> Self {
        let (jobs, inbox) = mpsc::channel::<Job<S>>();
        let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
            let mut state = start();
            while let Ok(job) = inbox.recv() {
                job(&mut state);
            }
        });
        if let Err(e) = spawned {
            tracing::error!("companion: {name} could not start: {e}");
        }
        Self(jobs)
    }

    pub fn ask<T: Send + 'static>(&self, f: impl FnOnce(&mut S) -> T + Send + 'static) -> Result<T> {
        let (tx, rx) = mpsc::sync_channel(1);
        // Given up on while it still waited its turn: it must not happen later.
        let dropped = Arc::new(AtomicBool::new(false));
        let skip = dropped.clone();
        let job: Job<S> = Box::new(move |state| {
            if !skip.load(Ordering::SeqCst) {
                let _ = tx.send(f(state));
            }
        });
        self.0.send(job).map_err(|_| Trouble::Failed("the computer cannot be reached".into()))?;
        rx.recv_timeout(LIMIT).map_err(|_| {
            dropped.store(true, Ordering::SeqCst);
            Trouble::Failed("the program did not answer".into())
        })
    }
}
