//! The old "Companion" addon. Companion is a feature of the desktop app now, switched in its
//! settings. The kind stays for stored agents, agent files and older apps, and a new app reads its
//! first level from it; it goes with the other compatibility code (#82).

use serde_json::{Value, json};

use crate::{
    integrations::kind::{AgentToolContext, Contribution, FieldType, IntegrationKind, KindField, KindListing},
    schema::{Integration, IntegrationFamily},
};

/// Not `computer`: addon ids are reserved tool category names, and the client tools use that one.
pub const ID: &str = "computer_use";

/// Both are on unless switched off. Borrowing means nothing without clicking and typing.
const SWITCHES: [&str; 2] = ["click_and_type", "borrow_input"];

pub struct ComputerUseKind;

impl IntegrationKind for ComputerUseKind {
    fn id(&self) -> &'static str {
        ID
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Addon
    }

    fn listing(&self) -> KindListing {
        KindListing {
            name: "Companion".into(),
            description: "See the windows you share, show you where to look, and click and type for you, in the desktop app's companion mode".into(),
            icon: ID.into(),
            fields: vec![
                KindField::new(SWITCHES[0], "Click and type", FieldType::Bool).default(json!(true)),
                KindField::new(SWITCHES[1], "Borrow your mouse and keyboard", FieldType::Bool).default(json!(true)),
            ],
        }
    }

    fn validate(&self, _name: &str, settings: &Value) -> Result<(), String> {
        let map = match settings {
            Value::Null => return Ok(()),
            Value::Object(map) => map,
            _ => return Err("settings must be an object".into()),
        };
        for (key, value) in map {
            if !SWITCHES.contains(&key.as_str()) {
                return Err(format!("the Companion addon has no setting called {key}"));
            }
            if !value.is_boolean() {
                return Err(format!("{key} is on or off"));
            }
        }
        Ok(())
    }

    /// Nothing is gained by adding it any more.
    fn agents_may_install(&self) -> bool {
        false
    }

    fn contribute(&self, _integration: &Integration, _ctx: &AgentToolContext) -> Contribution {
        Contribution::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::integrations::IntegrationKinds;

    #[test]
    fn agents_are_not_offered_it() {
        assert!(!ComputerUseKind.agents_may_install());
    }

    #[test]
    fn it_is_a_built_in_addon_with_two_switches_and_no_tools() {
        let kinds = IntegrationKinds::builtin();
        let listed = kinds.by_family(Some(IntegrationFamily::Addon));
        assert!(listed.iter().any(|k| k.id() == ID), "listed on a plain server");
        let fields = ComputerUseKind.listing().fields;
        assert_eq!(fields.iter().map(|f| f.key.as_ref()).collect::<Vec<_>>(), SWITCHES);
        for good in [Value::Null, json!({}), json!({ "click_and_type": false, "borrow_input": true })] {
            assert!(ComputerUseKind.validate("Companion", &good).is_ok(), "{good}");
        }
        for bad in [json!([]), json!({ "x": true }), json!({ "click_and_type": "yes" })] {
            assert!(ComputerUseKind.validate("Companion", &bad).is_err(), "{bad}");
        }
        assert_ne!(ID, "computer");
    }
}
