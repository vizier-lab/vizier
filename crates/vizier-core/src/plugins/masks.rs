//! Secrets are not a plugin's business: it is shown a numbered mark where a value stands, and
//! the marks in its answer are turned into the values again.

use serde_json::Value;

use crate::secrets::SecretRedactor;

const OPEN: &str = "⟦secret:";
const CLOSE: char = '⟧';

/// The marks given out for one question to the hooks.
#[derive(Default)]
pub struct Masks {
    /// What each form of a secret stands for in the text, the longest first.
    forms: Vec<(String, String)>,
}

impl Masks {
    /// Marks for the secrets the work knows of, none of which is written in `values` already:
    /// someone who types a mark must not get a secret for it.
    pub fn new(redactor: &SecretRedactor, values: &[&Value]) -> Self {
        let mut forms: Vec<String> = redactor.values().into_iter().flat_map(forms_of).collect();
        if forms.is_empty() {
            return Self::default();
        }
        forms.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        forms.dedup();
        let written: Vec<String> = values.iter().map(|value| value.to_string()).collect();
        let free = (1u32..).map(mark).filter(|mark| !written.iter().any(|text| text.contains(mark.as_str())));
        Self { forms: forms.into_iter().zip(free).collect() }
    }

    pub fn hide(&self, value: &mut Value) {
        self.each(value, |(secret, mark)| (secret, mark));
    }

    pub fn show(&self, value: &mut Value) {
        self.each(value, |(secret, mark)| (mark, secret));
    }

    fn each(&self, value: &mut Value, which: fn(&(String, String)) -> (&String, &String)) {
        if self.forms.is_empty() {
            return;
        }
        let replace = |text: &str| {
            self.forms.iter().map(which).fold(text.to_string(), |text, (from, to)| match text.contains(from.as_str()) {
                true => text.replace(from.as_str(), to),
                false => text,
            })
        };
        texts(value, &replace);
    }
}

fn mark(number: u32) -> String {
    format!("{OPEN}{number}{CLOSE}")
}

/// A secret as it is, and as it is written inside JSON that is itself a text.
fn forms_of(secret: String) -> Vec<String> {
    let quoted = Value::String(secret.clone()).to_string();
    let escaped = quoted[1..quoted.len() - 1].to_string();
    if escaped == secret { vec![secret] } else { vec![secret, escaped] }
}

/// Every text in `value`, keys included.
fn texts(value: &mut Value, replace: &dyn Fn(&str) -> String) {
    match value {
        Value::String(text) => *text = replace(text),
        Value::Array(items) => items.iter_mut().for_each(|item| texts(item, replace)),
        Value::Object(map) => {
            for (key, mut item) in std::mem::take(map) {
                texts(&mut item, replace);
                map.insert(replace(&key), item);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const TOKEN: &str = "token-abc-123";
    const ODD: &str = "pass\"word\\1";

    fn redactor() -> SecretRedactor {
        SecretRedactor::with_values([TOKEN.to_string(), ODD.to_string()])
    }

    fn there_and_back(value: Value) -> Value {
        let masks = Masks::new(&redactor(), &[&value]);
        let mut shown = value.clone();
        masks.hide(&mut shown);
        for secret in [TOKEN, ODD] {
            assert!(!shown.to_string().contains(secret), "{shown}");
        }
        masks.show(&mut shown);
        assert_eq!(shown, value);
        shown
    }

    #[test]
    fn a_secret_is_hidden_and_comes_back_in_keys_lists_and_quoted_json() {
        there_and_back(json!({ "header": format!("Bearer {TOKEN}"), TOKEN: [ODD, 1, null] }));
        let quoted = json!({ "password": ODD }).to_string();
        assert!(!quoted.contains(ODD), "the test needs a value that JSON writes differently");
        let value = json!({ "body": quoted });
        let mut shown = value.clone();
        Masks::new(&redactor(), &[&value]).hide(&mut shown);
        assert!(shown["body"].as_str().unwrap().contains(OPEN), "{shown}");
        there_and_back(value);
    }

    #[test]
    fn a_hook_can_take_a_secret_out() {
        let value = json!({ "text": format!("the key is {TOKEN}, bye") });
        let masks = Masks::new(&redactor(), &[&value]);
        let mut shown = value;
        masks.hide(&mut shown);
        let text = shown["text"].as_str().unwrap();
        let (start, end) = (text.find(OPEN).unwrap(), text.find(CLOSE).unwrap() + CLOSE.len_utf8());
        let mut answer = json!({ "text": format!("{}…{}", &text[..start], &text[end..]) });
        masks.show(&mut answer);
        assert_eq!(answer, json!({ "text": "the key is …, bye" }));
    }

    #[test]
    fn a_mark_somebody_typed_gives_them_nothing() {
        let value = json!({ "text": format!("{} and {}", mark(1), mark(2)), "key": TOKEN });
        let masks = Masks::new(&redactor(), &[&value]);
        let mut shown = value.clone();
        masks.hide(&mut shown);
        assert_eq!(shown["text"], value["text"]);
        masks.show(&mut shown);
        assert_eq!(shown, value);
    }
}
