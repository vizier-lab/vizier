//! Reading and changing single files.

use anyhow::Result;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{At, ProjectTool, write_file};
use crate::projects::{
    path::Place,
    policy::action::{Access, Action},
    refuse,
    walk::is_binary,
};

const DEFAULT_LINES: usize = 2000;
const MAX_LINE_CHARS: usize = 2000;
const MAX_CONTENT_BYTES: usize = 256 * 1024;
/// A file larger than this is neither read nor written.
const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

fn on(path: &str, access: Access, place: &Place) -> Result<Vec<Action>> {
    Ok(vec![Action::path(&place.find(path), access)])
}

/// The file's bytes, if it is one that can be worked on.
fn contents(path: &std::path::Path, shown: &str) -> Result<Vec<u8>> {
    let meta = std::fs::metadata(path).map_err(|_| refuse("not_found", format!("{shown} is not there.")))?;
    if !meta.is_file() {
        return Err(refuse("not_a_file", format!("{shown} is a folder. Use project_list_files.")));
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(refuse("too_large", format!("{shown} has {} bytes, which is too much to read.", meta.len())));
    }
    Ok(std::fs::read(path)?)
}

#[derive(Deserialize, JsonSchema)]
pub struct ReadFileInput {
    path: String,
    /// The first line, counted from 1.
    #[serde(default)]
    start_line: Option<usize>,
    /// The last line. Default: 2000 lines from the first.
    #[serde(default)]
    end_line: Option<usize>,
}

pub struct ReadFile;

impl ProjectTool for ReadFile {
    type Input = ReadFileInput;
    const NAME: &'static str = "read_file";
    const DESCRIPTION: &'static str = "Read a file of the project, or some of its lines. `content` has each line's number and a tab before it, which are not part of the file. `next_line` is where to go on when it was cut.";

    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        on(&input.path, Access::Read, place)
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        let found = at.place.find(&input.path);
        let bytes = contents(&found.path, &found.rel)?;
        if is_binary(&bytes) {
            return Ok(json!({ "path": found.rel, "binary": true, "size": bytes.len() }));
        }
        at.host.ledger.saw(&at.conversation, &found.path, &bytes);
        let text = String::from_utf8_lossy(&bytes);
        let total = text.lines().count();
        let start = input.start_line.unwrap_or(1).max(1);
        let end = input.end_line.unwrap_or(start.saturating_add(DEFAULT_LINES - 1)).min(total);
        let mut content = String::new();
        let mut last = start - 1;
        for (i, line) in text.lines().enumerate().take(end).skip(start - 1) {
            if content.len() > MAX_CONTENT_BYTES {
                break;
            }
            let cut: String = line.chars().take(MAX_LINE_CHARS).collect();
            let more = if cut.len() < line.len() { "…" } else { "" };
            content.push_str(&format!("{}\t{cut}{more}\n", i + 1));
            last = i + 1;
        }
        Ok(json!({ "path": found.rel, "content": content, "total_lines": total, "next_line": (last < total && last >= start).then_some(last + 1) }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct WriteFileInput {
    path: String,
    /// The whole of the file.
    content: String,
}

pub struct WriteFile;

impl ProjectTool for WriteFile {
    type Input = WriteFileInput;
    const NAME: &'static str = "write_file";
    const DESCRIPTION: &'static str = "Write a whole file, making its folders. For a file that is there already, read it first; to change part of one, use project_edit_file.";

    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        on(&input.path, Access::Write, place)
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        if input.content.len() as u64 > MAX_FILE_BYTES {
            return Err(refuse("too_large", "That is too much for one file."));
        }
        let found = at.place.find(&input.path);
        let _writing = at.host.writing.lock().unwrap_or_else(|e| e.into_inner());
        let created = !found.path.exists();
        if !created {
            at.host.ledger.check(&at.conversation, &found.path, &found.rel, &contents(&found.path, &found.rel)?)?;
        }
        write_file(&found.path, input.content.as_bytes())?;
        at.host.ledger.saw(&at.conversation, &found.path, input.content.as_bytes());
        at.changed.borrow_mut().push(found.rel.clone());
        Ok(json!({ "path": found.rel, "created": created }))
    }
}

#[derive(Deserialize, JsonSchema)]
pub struct EditFileInput {
    path: String,
    /// The exact text to replace, without line numbers. It must be in the file once.
    old_text: String,
    new_text: String,
    /// Replace it everywhere instead.
    #[serde(default)]
    replace_all: bool,
}

pub struct EditFile;

impl ProjectTool for EditFile {
    type Input = EditFileInput;
    const NAME: &'static str = "edit_file";
    const DESCRIPTION: &'static str = "Replace text in a file you have read. Refused, with the file unchanged, when the text is not there, is there more than once, or the file changed since you read it.";

    fn needs(input: &Self::Input, place: &Place) -> Result<Vec<Action>> {
        on(&input.path, Access::Write, place)
    }

    fn run(input: Self::Input, at: &At<'_>) -> Result<Value> {
        if input.old_text.is_empty() || input.old_text == input.new_text {
            return Err(refuse("invalid", "`old_text` must be some text, and other than `new_text`."));
        }
        let found = at.place.find(&input.path);
        let _writing = at.host.writing.lock().unwrap_or_else(|e| e.into_inner());
        let bytes = contents(&found.path, &found.rel)?;
        at.host.ledger.check(&at.conversation, &found.path, &found.rel, &bytes)?;
        let text = String::from_utf8(bytes).map_err(|_| refuse("not_text", format!("{} is not UTF-8 text.", found.rel)))?;
        // What the agent read shows no `\r`, so its text is matched without one.
        let ends = |t: &str| if text.contains("\r\n") { t.replace("\r\n", "\n").replace('\n', "\r\n") } else { t.to_string() };
        let (old, new) = (ends(&input.old_text), ends(&input.new_text));
        let lines: Vec<usize> = text.match_indices(&old).map(|(at, _)| text[..at].matches('\n').count() + 1).collect();
        match lines.len() {
            0 => return Err(refuse("text_not_found", format!("That text is not in {}.", found.rel))),
            2.. if !input.replace_all => {
                let some: Vec<String> = lines.iter().take(5).map(usize::to_string).collect();
                return Err(refuse("text_repeated", format!("That text is in {} {} times, on lines {}. Give more of what is around it, or set `replace_all`.", found.rel, lines.len(), some.join(", "))));
            }
            _ => {}
        }
        let changed = text.replace(&old, &new);
        write_file(&found.path, changed.as_bytes())?;
        at.host.ledger.saw(&at.conversation, &found.path, changed.as_bytes());
        at.changed.borrow_mut().push(found.rel.clone());
        Ok(json!({ "path": found.rel, "replaced": lines.len(), "first_line": lines[0] }))
    }
}
