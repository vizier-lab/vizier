//! What starting programs and keeping their output needs of the system.

/// Starts `command` without a console window flashing up on Windows.
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn no_window(command: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
}

/// Shorter ones would blank out ordinary words.
const SHORTEST_SECRET: usize = 6;

/// Blanks out known secrets in text that is kept or shown.
pub struct Redactor(Vec<String>);

impl Redactor {
    pub fn new(mut values: Vec<String>) -> Self {
        values.retain(|v| v.len() >= SHORTEST_SECRET);
        // Longest first, so one inside another leaves no rest.
        values.sort_by_key(|v| std::cmp::Reverse(v.len()));
        values.dedup();
        Self(values)
    }

    pub fn text(&self, text: &str) -> String {
        self.0.iter().fold(text.to_string(), |text, secret| text.replace(secret, "[secret]"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_blanked_out_whole_and_short_values_left() {
        let redactor = Redactor::new(vec!["dev".into(), "hunter22".into(), "hunter22-long".into()]);
        assert_eq!(redactor.text("dev hunter22-long hunter22"), "dev [secret] [secret]");
    }
}
