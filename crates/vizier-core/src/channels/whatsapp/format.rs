//! An agent's markdown as WhatsApp shows it, in messages of a readable size.

/// WhatsApp accepts far longer messages, but a phone folds and struggles with them.
pub const MESSAGE_LIMIT: usize = 4096;

/// `**bold**` and headings become WhatsApp's `*bold*`; code blocks are left alone.
pub fn to_whatsapp(markdown: &str) -> String {
    let mut in_code = false;
    markdown
        .lines()
        .map(|line| {
            if line.trim_start().starts_with("```") {
                in_code = !in_code;
                return "```".to_string();
            }
            if in_code {
                return line.to_string();
            }
            let heading = line.trim_start_matches('#');
            if heading.len() < line.len() && heading.starts_with(' ') {
                return format!("*{}*", heading.trim().replace("**", ""));
            }
            if line.matches("**").count() % 2 == 0 {
                line.replace("**", "*")
            } else {
                line.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Split into pieces of at most `limit` characters, at the last line or word break that fits.
pub fn chunks(text: &str, limit: usize) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let end = match rest.char_indices().nth(limit) {
            Some((end, _)) => end,
            None => {
                pieces.push(rest.to_string());
                break;
            }
        };
        let window = &rest[..end];
        let cut = window
            .rfind('\n')
            .or_else(|| window.rfind(' '))
            .filter(|cut| *cut > 0)
            .unwrap_or(end);
        pieces.push(rest[..cut].trim_end().to_string());
        rest = rest[cut..].trim_start();
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_and_headings_are_converted_outside_code() {
        assert_eq!(to_whatsapp("## Title\n**yes** 2**3"), "*Title*\n**yes** 2**3");
        assert_eq!(to_whatsapp("**yes**"), "*yes*");
        assert_eq!(to_whatsapp("```py\nx = 2**3**1\n```"), "```\nx = 2**3**1\n```");
        assert_eq!(to_whatsapp("#hashtag"), "#hashtag");
    }

    #[test]
    fn long_text_is_split_at_breaks_and_keeps_every_character() {
        assert_eq!(chunks("aaaa bbbb", 5), ["aaaa", "bbbb"]);
        assert_eq!(chunks("aaaaaaaa", 3), ["aaa", "aaa", "aa"]);
        assert_eq!(chunks("éééé", 2), ["éé", "éé"]);
        assert!(chunks("  ", 5).is_empty());
    }
}
