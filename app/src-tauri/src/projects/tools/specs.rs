//! Skills, and what a spec's requirements rest on. None of these can say that a requirement holds.

use anyhow::Result;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{At, ProjectTool};
use crate::projects::{path::Place, policy::action::Action, refuse, skills, specs::{self, evidence}};

#[derive(Deserialize, JsonSchema)]
pub struct ReadSkillInput {
    /// Without the slash.
    name: String,
}

pub struct ReadSkill;

impl ProjectTool for ReadSkill {
    type Input = ReadSkillInput;
    const NAME: &'static str = "read_skill";
    const DESCRIPTION: &'static str = "Load a project skill's instructions, to follow them. Files it names are in `folder`.";

    fn needs(_input: &Self::Input, _place: &Place) -> Result<Vec<Action>> {
        Ok(vec![])
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let name = input.name.trim_start_matches('/');
        let (text, folder) = skills::read(&at.place.cwd, name).ok_or_else(|| refuse("not_found", format!("The project has no skill “{name}”.")))?;
        let folder = folder.map(|f| at.place.find(&f.to_string_lossy()).rel);
        let mut reply = json!({ "name": name, "instructions": text, "folder": folder });
        if name == "specify" {
            reply["next_number"] = json!(specs::next_number(at.place));
        }
        // Which decisions the person approved is written in no file.
        let session = at.store.session(&at.project.id, at.topic)?;
        if let Some(spec) = session.and_then(|s| s.spec).and_then(|path| specs::read(at.place, &path).ok()) {
            reply["spec"] = evidence::progress(at.store, &at.project.id, &spec)?;
        }
        Ok(reply)
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct AttachEvidenceInput {
    /// The spec's path.
    spec: String,
    /// The scenario, such as FR-001.2, the requirement where it has none, or a decision of the plan, such as AD1.
    requirement: String,
    /// The run of its check, from project_run_command.
    run_id: String,
}

pub struct AttachEvidence;

impl ProjectTool for AttachEvidence {
    type Input = AttachEvidenceInput;
    const NAME: &'static str = "attach_evidence";
    const DESCRIPTION: &'static str = "Attach the run that proves a scenario of a spec, or a requirement without any: its own check, exactly as the plan (or the spec) writes it, ended with exit 0 and with its files unchanged since.";

    fn needs(_input: &Self::Input, _place: &Place) -> Result<Vec<Action>> {
        Ok(vec![])
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        evidence::attach(at.store, &at.project.id, at.place, &input.spec, &input.requirement, &input.run_id)?;
        at.changed.borrow_mut().push(input.spec);
        Ok(json!({ "attached": input.requirement }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct RaiseQuestionInput {
    /// The spec's path.
    spec: String,
    /// Such as FR-001, or one scenario of it: FR-001.2.
    requirement: String,
    /// What you need to know. Leave it out once you know: the mark is taken away.
    #[serde(default)]
    question: Option<String>,
}

pub struct RaiseQuestion;

impl ProjectTool for RaiseQuestion {
    type Input = RaiseQuestionInput;
    const NAME: &'static str = "raise_question";
    const DESCRIPTION: &'static str = "Mark a requirement as waiting for the person. This only marks it: ask with ask_question. Call it again without `question` once it is answered.";

    fn needs(_input: &Self::Input, _place: &Place) -> Result<Vec<Action>> {
        Ok(vec![])
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let question = input.question.as_deref().map(str::trim).filter(|q| !q.is_empty());
        evidence::question(at.store, &at.project.id, at.place, &input.spec, &input.requirement, question)?;
        at.changed.borrow_mut().push(input.spec);
        Ok(json!({ "requirement": input.requirement, "waiting": question.is_some() }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct ProposeSpecInput {
    /// Why this task is large or risky enough, in one sentence.
    why: String,
}

pub struct ProposeSpec;

impl ProjectTool for ProposeSpec {
    type Input = ProposeSpecInput;
    const NAME: &'static str = "propose_spec";
    const DESCRIPTION: &'static str = "Before you suggest writing a spec first, call this: it can be used once in a conversation, and then only for a change that is large or risky. It says how to ask.";
    const ONCE: bool = true;

    fn needs(_input: &Self::Input, _place: &Place) -> Result<Vec<Action>> {
        Ok(vec![])
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        if !at.store.propose_spec(&at.project.id, at.topic)? {
            return Err(refuse("already_proposed", "A spec was suggested in this conversation already. Go on without one unless the person asks for it."));
        }
        Ok(json!({
            "next": "Ask with ask_question whether to write a spec first, with the choices “Write a spec” and “Just build it”. If they want one, load the skill `specify`. If not, build it and don't bring it up again.",
            "why": input.why,
        }))
    }
}
