//! What a dream is told: the learning journal entries it has to work through.

use crate::schema::learning::{LearningChange, LearningEntry};

/// At most this many entries, or this much of their text, go in one turn.
const BATCH_ENTRIES: usize = 40;
const BATCH_CHARS: usize = 24_000;

const INSTRUCTION: &str = "# Dream

You are tidying up what you learned from your chats. Nobody is reading as you work. Below are the \
entries of your learning journal that no dream has reviewed: what you saved or noticed after \
chats. They say where to look.

- Open each memory as it is now before changing it, and search for others on the same topic. \
Someone may have changed it since.
- Merge duplicates, settle contradictions, correct what is out of date and tighten wording. Prefer \
small edits, and keep what people wrote. Any of your memories may be changed; do not rewrite one \
without a reason.
- A workflow noticed in several entries becomes a function when its steps are fixed \
(`create_custom_tool`), or a skill when it needs judgment (`create_skill`). Look through \
`list_custom_tools` and `list_skills` first, and improve one rather than add a near-duplicate.
- The files of a chat below can be listed with `list_session_files(session=\"<chat>\")`. Keep one \
that is worth keeping with `promote_artifact`.

End with a short report of what you changed and why.

# Entries";

/// One entry as the dream reads it.
pub(crate) fn entry_block(entry: &LearningEntry, changes: &[LearningChange]) -> String {
    let mut block = format!(
        "## {} · chat `{}`",
        entry.created_at.format("%Y-%m-%d %H:%M"),
        entry.session.to_slug()
    );
    for (heading, items) in [("Learned", &entry.learned), ("Noticed, not acted on", &entry.noticed)] {
        if !items.is_empty() {
            block.push_str(&format!("\n{heading}:"));
            for item in items {
                block.push_str(&format!("\n- {item}"));
            }
        }
    }
    if !changes.is_empty() {
        block.push_str("\nChanged then:");
        for change in changes {
            let name = match change.bundle.as_str() {
                "" => change.name.clone(),
                bundle => format!("{bundle}/{}", change.name),
            };
            block.push_str(&format!(
                "\n- {} `{name}` ({})",
                change.kind.as_str(),
                change.action.as_str()
            ));
        }
    }
    block
}

/// How many of `blocks`, in order, go in each turn. One block longer than a turn's share goes
/// alone.
pub(crate) fn batches(blocks: &[String]) -> Vec<usize> {
    let mut sizes = vec![];
    let (mut count, mut chars) = (0, 0);
    for block in blocks {
        let length = block.chars().count();
        if count > 0 && (count == BATCH_ENTRIES || chars + length > BATCH_CHARS) {
            sizes.push(count);
            (count, chars) = (0, 0);
        }
        count += 1;
        chars += length;
    }
    if count > 0 {
        sizes.push(count);
    }
    sizes
}

pub(crate) fn instruction(blocks: &[String]) -> String {
    format!("{INSTRUCTION}\n\n{}", blocks.join("\n\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{
        VizierChannelId, VizierSession,
        learning::{ChangeAction, ChangeKind},
    };

    #[test]
    fn learning_an_entry_reads_with_its_chat_and_what_it_changed() {
        let entry = LearningEntry {
            id: "r1".into(),
            agent_id: "atlas".into(),
            session: VizierSession("atlas".into(), VizierChannelId::System, Some("t".into())),
            learned: vec!["Deploys are on Tuesdays".into()],
            noticed: vec![],
            created_at: crate::time::now(),
            reviewed_by: None,
            reviewed_at: None,
        };
        let change = LearningChange {
            kind: ChangeKind::Memory,
            action: ChangeAction::Updated,
            bundle: "work".into(),
            name: "deploys".into(),
            seq: 2,
        };
        let text = instruction(&[entry_block(&entry, &[change])]);

        assert!(text.starts_with("# Dream\n"), "{text}");
        for needle in [
            "Learned:\n- Deploys are on Tuesdays",
            "- memory `work/deploys` (updated)",
            &entry.session.to_slug(),
            "create_custom_tool",
            "as it is now",
        ] {
            assert!(text.contains(needle), "{needle}: {text}");
        }
        assert!(!text.contains("Noticed, not acted on:"), "{text}");
    }

    #[test]
    fn learning_entries_are_split_by_number_and_by_length() {
        let short = vec!["x".to_string(); 90];
        assert_eq!(batches(&short), [40, 40, 10]);
        let long = vec!["x".repeat(10_000); 3];
        assert_eq!(batches(&long), [2, 1]);
        assert_eq!(batches(&["x".repeat(30_000), "y".into()]), [1, 1]);
        assert!(batches(&[]).is_empty());
    }
}
