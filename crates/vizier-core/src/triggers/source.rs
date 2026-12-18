//! A trigger kind's background source: one long-running loop per kind on the control node.

use std::sync::Arc;

use crate::{dependencies::VizierDependencies, runtime::Gate};

#[async_trait::async_trait]
pub trait TriggerSource: Send + Sync {
    /// The kind id it serves.
    fn id(&self) -> &'static str;

    /// Never returns. Runs while the node owns control.
    async fn run(&self, deps: VizierDependencies, gate: Arc<dyn Gate>);
}
