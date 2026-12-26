//! Moving a running tool call to the background.
//!
//! When a person has a waiting message read now, the turn stops waiting for the call it is on.
//! A script need not be lost for that: `execute_python` offers its run here, the turn asks for
//! it (`request`), and the tool hands the same run, still going, to `DetachedScripts`.
//!
//! What a script does with the turn itself (asking the person, using their client, ending the
//! turn) cannot follow it. Such a call holds the script in the turn while it runs, and is refused
//! once the script has moved. Both sides change one value under one lock, so a call either
//! holds before the move or sees it.

use std::sync::Arc;

use tokio::{sync::watch, time::Instant};

use crate::schema::DetachedScriptId;

#[derive(Debug, Clone)]
enum Stage {
    InTurn {
        /// The tool can hand its run over.
        offered: bool,
        /// Calls in flight, or done, that need the turn.
        holds: usize,
    },
    /// Asked for, not yet recorded.
    Moving,
    Moved(Moved),
}

/// The background script a call became.
#[derive(Debug, Clone)]
pub struct Moved {
    pub id: DetachedScriptId,
    pub deadline: Instant,
}

/// One tool call's way out of its turn. The default is a call that can only be cut off.
#[derive(Debug, Clone, Default)]
pub struct Handoff(Option<Arc<watch::Sender<Stage>>>);

impl Handoff {
    /// For a call of a turn a person can steer.
    pub fn new() -> Self {
        let (stage, _) = watch::channel(Stage::InTurn { offered: false, holds: 0 });
        Self(Some(Arc::new(stage)))
    }

    /// The tool is ready to hand its run over when asked.
    pub fn offer(&self) {
        if let Some(stage) = &self.0 {
            stage.send_if_modified(|stage| match stage {
                Stage::InTurn { offered, .. } => !std::mem::replace(offered, true),
                _ => false,
            });
        }
    }

    /// Ask for the run to move. False when it can only be cut off: nothing offered it, or the
    /// script needs the turn.
    pub fn request(&self) -> bool {
        self.0.as_ref().is_some_and(|stage| {
            stage.send_if_modified(|stage| {
                let movable = matches!(stage, Stage::InTurn { offered: true, holds: 0 });
                if movable {
                    *stage = Stage::Moving;
                }
                movable
            })
        })
    }

    /// Returns once the turn asked for the run; never, for a call that can only be cut off.
    pub async fn requested(&self) {
        self.wait(|stage| !matches!(stage, Stage::InTurn { .. })).await;
    }

    /// The run is recorded as a background script.
    pub fn complete(&self, moved: Moved) {
        if let Some(stage) = &self.0 {
            stage.send_replace(Stage::Moved(moved));
        }
    }

    /// The background script this became, if it moved. Waits out a move in progress.
    pub async fn moved(&self) -> Option<Moved> {
        self.0.as_ref()?;
        match self.wait(|stage| !matches!(stage, Stage::Moving)).await {
            Stage::Moved(moved) => Some(moved),
            _ => None,
        }
    }

    /// Keep the script in its turn until the hold is dropped. `None` once it is leaving.
    pub fn hold(&self) -> Option<Hold> {
        let Some(stage) = &self.0 else {
            return Some(Hold(None));
        };
        stage
            .send_if_modified(|stage| match stage {
                Stage::InTurn { holds, .. } => {
                    *holds += 1;
                    true
                }
                _ => false,
            })
            .then(|| Hold(Some(stage.clone())))
    }

    async fn wait(&self, until: impl Fn(&Stage) -> bool) -> Stage {
        if let Some(stage) = &self.0
            && let Ok(stage) = stage.subscribe().wait_for(|stage| until(stage)).await
        {
            return stage.clone();
        }
        std::future::pending().await
    }
}

/// Keeps a script in its turn while it lives.
pub struct Hold(Option<Arc<watch::Sender<Stage>>>);

impl Hold {
    /// Keep it there for good: the call changed how the turn ends.
    pub fn for_good(mut self) {
        self.0 = None;
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        if let Some(stage) = &self.0 {
            stage.send_if_modified(|stage| match stage {
                Stage::InTurn { holds, .. } => {
                    *holds = holds.saturating_sub(1);
                    true
                }
                _ => false,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_an_offered_run_that_does_not_need_the_turn_moves() {
        assert!(!Handoff::default().request(), "nothing to move");
        let handoff = Handoff::new();
        assert!(!handoff.request(), "not offered");
        handoff.offer();

        let hold = handoff.hold().unwrap();
        assert!(!handoff.request(), "held");
        drop(hold);
        assert!(handoff.request());
        assert!(!handoff.request(), "asked once");
        assert!(handoff.hold().is_none(), "too late to need the turn");

        handoff.requested().await;
        handoff.complete(Moved { id: "d_1".into(), deadline: Instant::now() });
        assert_eq!(handoff.moved().await.unwrap().id, "d_1");
    }

    #[tokio::test]
    async fn a_run_that_changed_how_the_turn_ends_stays() {
        let handoff = Handoff::new();
        handoff.offer();
        handoff.hold().unwrap().for_good();
        assert!(!handoff.request());
        assert!(handoff.moved().await.is_none());
    }
}
