//! How a word query is split, matched and ordered. Done in Rust so that results do not
//! differ between database backends.

const MAX_WORDS: usize = 8;
const MAX_WORD: usize = 64;
const EXCERPT: usize = 140;
/// Characters shown before the first match.
const LEAD: usize = 40;

/// The words of a query, lower-cased. Everything but letters and digits separates them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Words(pub Vec<String>);

impl Words {
    pub fn parse(query: &str) -> Self {
        Self(
            query
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .take(MAX_WORDS)
                .map(|w| w.chars().take(MAX_WORD).flat_map(char::to_lowercase).collect())
                .collect(),
        )
    }

    /// Whether there is enough to search for.
    pub fn is_searchable(&self) -> bool {
        self.0.iter().map(|w| w.chars().count()).sum::<usize>() >= 2
    }
}

/// Where a word begins one of the text's words: a character range.
struct Found {
    start: usize,
    end: usize,
    word: usize,
    whole: bool,
}

fn find(text: &[char], words: &Words) -> Vec<Found> {
    let mut found = Vec::new();
    for start in 0..text.len() {
        if !text[start].is_alphanumeric() || (start > 0 && text[start - 1].is_alphanumeric()) {
            continue;
        }
        for (word, needle) in words.0.iter().enumerate() {
            let mut lowered = text[start..]
                .iter()
                .enumerate()
                .flat_map(|(i, c)| c.to_lowercase().map(move |l| (start + i, l)));
            let mut end = start;
            let matched = needle.chars().all(|wanted| {
                lowered.next().is_some_and(|(at, c)| {
                    end = at + 1;
                    c == wanted
                })
            });
            if matched {
                let whole = text.get(end).is_none_or(|c| !c.is_alphanumeric());
                found.push(Found { start, end, word, whole });
            }
        }
    }
    found
}

/// A better match compares greater: more words found whole, then more of them in the title.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Score {
    whole: usize,
    in_title: usize,
}

/// `None` unless every word begins a word of the title, the body or `extra`.
pub fn score(words: &Words, title: &str, body: &str, extra: &str) -> Option<Score> {
    let mut present = vec![false; words.0.len()];
    let mut whole = vec![false; words.0.len()];
    let mut in_title = vec![false; words.0.len()];
    for (index, text) in [title, body, extra].into_iter().enumerate() {
        let chars: Vec<char> = text.chars().collect();
        for found in find(&chars, words) {
            present[found.word] = true;
            whole[found.word] |= found.whole;
            in_title[found.word] |= index == 0;
        }
    }
    present.iter().all(|p| *p).then(|| Score {
        whole: whole.iter().filter(|w| **w).count(),
        in_title: in_title.iter().filter(|w| **w).count(),
    })
}

fn ranges(found: &[Found], from: usize, to: usize, shift: usize) -> Vec<[usize; 2]> {
    let mut out: Vec<[usize; 2]> = Vec::new();
    for f in found.iter().filter(|f| f.start >= from && f.end <= to) {
        let range = [f.start - from + shift, f.end - from + shift];
        match out.last_mut() {
            Some(last) if range[0] <= last[1] => last[1] = last[1].max(range[1]),
            _ => out.push(range),
        }
    }
    out
}

/// The character ranges of `text` to show bold.
pub fn highlight(text: &str, words: &Words) -> Vec<[usize; 2]> {
    let chars: Vec<char> = text.chars().collect();
    ranges(&find(&chars, words), 0, chars.len(), 0)
}

/// About a line of `body` around the first match, and what to show bold in it. `None` when no
/// word is in the body.
pub fn excerpt(body: &str, words: &Words) -> Option<(String, Vec<[usize; 2]>)> {
    let line = body.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = line.chars().collect();
    let found = find(&chars, words);
    let first = found.first()?.start;

    let mut from = first.saturating_sub(LEAD);
    // Not in the middle of a word.
    while from > 0 && from < first && chars[from - 1] != ' ' {
        from += 1;
    }
    let mut to = (from + EXCERPT).min(chars.len());
    if to < chars.len()
        && let Some(space) = chars[from..to].iter().rposition(|c| *c == ' ')
        && from + space > first
    {
        to = from + space;
    }

    let mut out = String::new();
    if from > 0 {
        out.push('…');
    }
    out.extend(&chars[from..to]);
    if to < chars.len() {
        out.push('…');
    }
    Some((out, ranges(&found, from, to, usize::from(from > 0))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(q: &str) -> Words {
        Words::parse(q)
    }

    #[test]
    fn a_query_is_only_words() {
        assert_eq!(words("\"Invoice\" OR -drop*").0, ["invoice", "or", "drop"]);
        assert_eq!(words("a b c d e f g h i j").0.len(), 8);
        assert!(!words("a ?").is_searchable());
        assert!(words("Üb").is_searchable());
    }

    #[test]
    fn every_word_is_needed_and_matches_from_its_start() {
        let q = words("invo hart");
        assert!(score(&q, "Hartmann", "two invoices", "").is_some());
        assert!(score(&q, "Invoices", "nobody", "").is_none());
        assert!(score(&words("voice"), "invoice", "", "").is_none());
    }

    #[test]
    fn whole_words_and_titles_rank_first() {
        let q = words("invoice");
        let whole = score(&q, "Notes", "one invoice", "").unwrap();
        let prefix = score(&q, "Invoices", "", "").unwrap();
        let both = score(&q, "Invoice", "", "").unwrap();
        assert!(whole > prefix);
        assert!(both > whole);
    }

    #[test]
    fn an_excerpt_surrounds_the_first_match() {
        let body = format!("{} the Invoice arrived {}", "before ".repeat(20), "after ".repeat(40));
        let (text, matches) = excerpt(&body, &words("invoice")).unwrap();
        assert!(text.starts_with('…') && text.ends_with('…'));
        assert!(text.chars().count() <= EXCERPT + 2);
        let [start, end] = matches[0];
        let shown: String = text.chars().skip(start).take(end - start).collect();
        assert_eq!(shown, "Invoice");
        assert!(excerpt("nothing here", &words("invoice")).is_none());
    }
}
