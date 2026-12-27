use std::sync::Arc;

use serde_json::Value;

use crate::{
    channels::{
        readers::Reader,
        whatsapp::{WhatsAppChannelReader, WhatsAppSettings, digits},
    },
    dependencies::VizierDependencies,
    integrations::kind::{
        AgentToolContext, Contribution, FieldType, IntegrationKind, KindField, KindListing,
        string_setting,
    },
    schema::{ChannelPlatform, Integration, IntegrationFamily},
};

pub struct WhatsAppKind;

fn allowed_numbers(settings: &Value) -> Vec<String> {
    settings
        .get("allowed_numbers")
        .and_then(Value::as_array)
        .map(|entries| {
            entries
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

impl IntegrationKind for WhatsAppKind {
    fn id(&self) -> &'static str {
        "whatsapp"
    }

    fn required_flag(&self) -> Option<&'static str> {
        Some("channel-whatsapp")
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Channel
    }

    fn platform(&self) -> Option<ChannelPlatform> {
        Some(ChannelPlatform::WhatsApp)
    }

    fn listing(&self) -> KindListing {
        KindListing {
            name: "WhatsApp".into(),
            description: "Chat with the agent on WhatsApp, as a linked device (unofficial)".into(),
            icon: "whatsapp".into(),
            fields: vec![
                KindField::new("phone_number", "Phone number", FieldType::String).required(),
                KindField::new("allowed_numbers", "Allowed numbers", FieldType::StringList),
                KindField::new("groups", "Read group chats", FieldType::Bool)
                    .default(Value::Bool(false)),
            ],
        }
    }

    /// The number is stored as digits only: it is what a second connection is compared with.
    fn validate(&self, _name: &str, settings: &Value) -> Result<(), String> {
        let phone = string_setting(settings, "phone_number")
            .ok_or("the account's phone number is required")?;
        if digits(phone).as_deref() != Some(phone) {
            return Err(
                "write the phone number as digits with the country code and nothing else, \
                 for example 6281234567890"
                    .into(),
            );
        }
        // No list answers anyone: right for a number that belongs to the agent alone.
        match allowed_numbers(settings)
            .iter()
            .find(|entry| entry.trim() != "*" && digits(entry).is_none())
        {
            Some(entry) => Err(format!(
                "'{entry}' is not a phone number with a country code, or *"
            )),
            None => Ok(()),
        }
    }

    fn contribute(&self, _integration: &Integration, _ctx: &AgentToolContext) -> Contribution {
        Contribution::default()
    }

    fn reader(
        &self,
        integration: &Integration,
        agent_id: &str,
        deps: &VizierDependencies,
    ) -> Option<(ChannelPlatform, Reader)> {
        let settings = WhatsAppSettings {
            phone_number: string_setting(&integration.settings, "phone_number")?.to_string(),
            allowed_numbers: allowed_numbers(&integration.settings),
            groups: integration.settings.get("groups").and_then(Value::as_bool) == Some(true),
        };
        let reader = WhatsAppChannelReader::new(
            integration.id.clone(),
            agent_id.into(),
            settings,
            deps.clone(),
        );
        Some((ChannelPlatform::WhatsApp, Arc::new(reader)))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_number_is_required_and_the_allowed_list_is_optional() {
        for ok in [
            json!({"phone_number": "6281234567890", "allowed_numbers": ["+62 811 111 1111"]}),
            json!({"phone_number": "6281234567890", "allowed_numbers": []}),
            json!({"phone_number": "6281234567890"}),
        ] {
            assert!(WhatsAppKind.validate("wa", &ok).is_ok(), "{ok}");
        }
        for bad in [
            json!({"allowed_numbers": ["*"]}),
            json!({"phone_number": "+6281234567890", "allowed_numbers": ["*"]}),
            json!({"phone_number": "081234567890", "allowed_numbers": ["*"]}),
            json!({"phone_number": "6281234567890", "allowed_numbers": ["bob"]}),
        ] {
            assert!(WhatsAppKind.validate("wa", &bad).is_err(), "{bad}");
        }
    }
}
