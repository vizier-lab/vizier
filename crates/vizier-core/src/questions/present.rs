//! Putting a question set in front of the person: the one path to it, whichever tool asks.

use crate::{
    agents::tools::ToolContext,
    error::VizierError,
    questions::{
        Questions, limits,
        model::{QuestionSet, QuestionSetRecord, QuestionState},
        submit, validate,
    },
    storage::{VizierStorage, question::QuestionStorage},
    transport::VizierTransport,
};

/// 8 characters of a uuid's hex: long enough that two sets in one conversation cannot collide,
/// short enough that a control id fits Telegram's 64-byte `callback_data`.
fn short_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()[..limits::SHORT_ID_BYTES].to_string()
}

/// Validate `set`, show it in the turn's conversation and store it. It uses up the turn's one
/// set; a refused one does not.
pub async fn present(
    storage: &VizierStorage,
    transport: &VizierTransport,
    questions: &Questions,
    ctx: &ToolContext,
    set: QuestionSet,
) -> Result<QuestionSetRecord, VizierError> {
    if !ctx.interactive {
        return Err(VizierError(
            "nobody can answer here: this turn is unattended, so ask in your reply instead"
                .into(),
        ));
    }
    // One set per turn. A refused call does not use the turn's one up.
    if !ctx.questions.may_ask() {
        return Err(VizierError(format!(
            "this turn already asked a question set ({}); a turn may present one, so use the \
             answers you have or ask again in your next turn",
            ctx.questions.asked().unwrap_or_default()
        )));
    }

    // Everything wrong, at once: the agent gets one round to correct the call.
    if let Err(problems) = validate::validate_set(&set) {
        return Err(VizierError(
            problems
                .iter()
                .map(|p| p.to_string())
                .collect::<Vec<_>>()
                .join("\n"),
        ));
    }

    let mut record = QuestionSetRecord {
        set_id: uuid::Uuid::new_v4().to_string(),
        short_id: short_id(),
        session: ctx.session.clone(),
        state: QuestionState::Pending,
        set,
        answers: None,
        answerer: None,
        controls: None,
        created_at: crate::time::now(),
        closed_at: None,
    };

    // A channel posts through its own reader, and a failed post fails the call so the turn
    // continues and the agent knows the questions were never shown. The WebUI needs
    // no surface: its card is the history entry below.
    if let Some((_, surface)) = questions.surface_for(&ctx.session) {
        match surface.present(&record).await {
            Ok(controls) => {
                storage
                    .set_question_controls(&record.set_id, &controls)
                    .await
                    .map_err(|e| VizierError(e.to_string()))?;
                record.controls = Some(controls);
            }
            Err(e) => {
                return Err(VizierError(format!(
                    "the questions could not be delivered, so nothing was asked: {e}"
                )));
            }
        }
    }

    storage
        .create_question_set(&record)
        .await
        .map_err(|e| VizierError(e.to_string()))?;
    submit::record_set(storage, transport, &ctx.session, &record).await;
    super::home_changed(transport, &ctx.session);
    ctx.questions.record_asked(&record.set_id);
    Ok(record)
}
