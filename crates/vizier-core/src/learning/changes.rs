//! What a reflection changed outside its memory and functions, whose own writes record it: skills
//! and scheduled tasks, recorded right after each is saved.

use crate::{
    agents::tools::ToolContext,
    schema::{
        VizierChannelId,
        learning::{ChangeAction, ChangeKind, LearningChange},
    },
    storage::{VizierStorage, learning::LearningStorage},
};

/// Records the change when `ctx` is a reflection's; does nothing for any other session. A record
/// that cannot be written is logged: the change itself is already made.
pub(crate) async fn record(
    storage: &VizierStorage,
    ctx: &ToolContext,
    kind: ChangeKind,
    action: ChangeAction,
    name: &str,
) {
    let (VizierChannelId::Reflection(_), Some(reflection_id)) = (&ctx.session.1, &ctx.session.2)
    else {
        return;
    };
    let change = LearningChange {
        kind,
        action,
        bundle: String::new(),
        name: name.to_string(),
        seq: 0,
    };
    if let Err(e) = storage
        .learning_record_change(&ctx.session.0, reflection_id, &change)
        .await
    {
        tracing::warn!(agent_id = %ctx.session.0, "could not record what a reflection changed: {e}");
    }
}
