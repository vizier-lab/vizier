//! The old "Web browser" addon. The browser is a feature of the desktop app now, switched in its
//! settings. The kind stays for stored agents, agent files and older apps, which offer the browser
//! only to agents that have it; it goes with the other compatibility code (#82).

use serde_json::Value;

use crate::{
    integrations::kind::{AgentToolContext, Contribution, IntegrationKind, KindListing},
    schema::{Integration, IntegrationFamily},
};

/// Not `browser`: addon ids are reserved tool category names, and the client tools use that one.
pub const ID: &str = "web_browser";

pub struct WebBrowserKind;

impl IntegrationKind for WebBrowserKind {
    fn id(&self) -> &'static str {
        ID
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Addon
    }

    fn listing(&self) -> KindListing {
        KindListing {
            name: "Web browser".into(),
            description: "Browse web pages on your computer while you chat in the desktop app".into(),
            icon: ID.into(),
            fields: vec![],
        }
    }

    /// No settings: `{}` and null are both fine.
    fn validate(&self, _name: &str, settings: &Value) -> Result<(), String> {
        match settings {
            Value::Null => Ok(()),
            Value::Object(map) if map.is_empty() => Ok(()),
            _ => Err("the Web browser addon has no settings".into()),
        }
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
    use serde_json::json;

    use super::*;
    use crate::integrations::IntegrationKinds;

    #[test]
    fn agents_are_not_offered_it() {
        assert!(!WebBrowserKind.agents_may_install());
    }

    #[test]
    fn it_is_a_built_in_addon_without_settings_or_tools() {
        let kinds = IntegrationKinds::builtin();
        let listed = kinds.by_family(Some(IntegrationFamily::Addon));
        assert!(listed.iter().any(|k| k.id() == ID), "listed on a plain server");
        assert!(WebBrowserKind.listing().fields.is_empty());
        assert!(WebBrowserKind.validate("Web browser", &json!({})).is_ok());
        assert!(WebBrowserKind.validate("Web browser", &Value::Null).is_ok());
        assert!(WebBrowserKind.validate("Web browser", &json!({"x": 1})).is_err());
        assert_ne!(WebBrowserKind.id(), "browser");
    }
}
