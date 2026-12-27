//! What a plugin or its build prints: the newest part is kept, secrets taken out.

use std::{collections::VecDeque, sync::Arc};

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncBufRead, AsyncBufReadExt};

use crate::secrets::SecretRedactor;

/// A longer line is cut.
const MAX_LINE: usize = 8 << 10;

/// A part of some output.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
pub struct OutputPart {
    pub text: String,
    /// Pass as `after` for what comes next.
    pub next: u64,
    /// Something before this part is no longer kept.
    pub cut: bool,
}

impl OutputPart {
    /// The part after `after` of a text whose first byte is byte `start` of the output.
    pub fn of(text: &str, start: u64, after: u64) -> Self {
        let next = start + text.len() as u64;
        // An offset from another output than this one starts over.
        let after = if after > next { 0 } else { after };
        let mut from = after.saturating_sub(start) as usize;
        while !text.is_char_boundary(from) {
            from += 1;
        }
        Self { text: text[from..].to_string(), next, cut: after < start }
    }
}

#[derive(Default)]
struct Kept {
    lines: VecDeque<String>,
    /// How many bytes were let go before the first line kept.
    start: u64,
    bytes: usize,
}

/// Shared by whoever writes a program's output and whoever reads it.
#[derive(Clone)]
pub struct Output {
    kept: Arc<Mutex<Kept>>,
    redactor: Arc<SecretRedactor>,
    limit: usize,
}

impl Output {
    pub fn new(limit: usize) -> Self {
        Self { kept: Arc::default(), redactor: Arc::default(), limit }
    }

    /// Take this value out of everything written from now on.
    pub fn hide(&self, secret: &str) {
        self.redactor.arm(secret);
    }

    pub fn line(&self, line: &str) {
        let mut line = self.redactor.text(line);
        line.push('\n');
        let mut kept = self.kept.lock();
        kept.bytes += line.len();
        kept.lines.push_back(line);
        while kept.bytes > self.limit {
            let Some(gone) = kept.lines.pop_front() else { break };
            kept.bytes -= gone.len();
            kept.start += gone.len() as u64;
        }
    }

    /// Everything kept, and which byte of the whole output it starts at.
    pub fn snapshot(&self) -> (u64, String) {
        let kept = self.kept.lock();
        (kept.start, kept.lines.iter().map(String::as_str).collect())
    }

    /// How many bytes were written so far.
    pub fn end(&self) -> u64 {
        let kept = self.kept.lock();
        kept.start + kept.bytes as u64
    }

    /// Write every line of `from` until it ends.
    pub async fn follow(self, from: impl AsyncBufRead + Unpin) {
        let mut from = from;
        while let Ok(Some((line, _))) = next_line(&mut from, MAX_LINE).await {
            self.line(String::from_utf8_lossy(&line).trim_end());
        }
    }
}

/// The next line without its end, at most `limit` bytes of it, and whether it was longer. However
/// long the line is, no more than `limit` is held.
pub(super) async fn next_line(
    from: &mut (impl AsyncBufRead + Unpin),
    limit: usize,
) -> std::io::Result<Option<(Vec<u8>, bool)>> {
    let (mut line, mut cut, mut read_any) = (vec![], false, false);
    loop {
        let chunk = from.fill_buf().await?;
        if chunk.is_empty() {
            return Ok(read_any.then_some((line, cut)));
        }
        read_any = true;
        let end = chunk.iter().position(|byte| *byte == b'\n');
        let part = &chunk[..end.unwrap_or(chunk.len())];
        let room = limit - line.len();
        cut |= part.len() > room;
        line.extend_from_slice(&part[..part.len().min(room)]);
        let used = end.map_or(chunk.len(), |at| at + 1);
        from.consume(used);
        if end.is_some() {
            return Ok(Some((line, cut)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_the_newest_part_is_kept_without_secrets() {
        let output = Output::new(20);
        output.hide("hunter22");
        output.line("the first line is let go");
        output.line("key=hunter22");
        let (start, text) = output.snapshot();
        assert!(start > 0 && !text.contains("hunter22"), "{start} {text}");
        let part = OutputPart::of(&text, start, 0);
        assert!(part.cut);
        assert_eq!(OutputPart::of(&text, start, part.next), OutputPart { text: String::new(), next: output.end(), cut: false });
    }

    #[tokio::test]
    async fn a_line_without_an_end_is_not_held() {
        let flood = vec![b'x'; 100_000];
        let mut from = tokio::io::BufReader::new(&flood[..]);
        let (line, cut) = next_line(&mut from, 64).await.unwrap().unwrap();
        assert_eq!((line.len(), cut), (64, true));
        assert!(next_line(&mut from, 64).await.unwrap().is_none());
    }
}
