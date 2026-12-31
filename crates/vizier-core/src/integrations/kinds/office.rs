//! The built-in `office` addon: read and write Word and Excel files. It has no
//! settings; its tools are present when the integration is, and listed under the `office`
//! category.

use serde_json::Value;

use crate::{
    agents::tools::{
        VizierToolSet,
        office::{
            OfficeDocxRead, OfficeDocxWrite, OfficePdfRead, OfficePdfRenderPage,
            OfficePdfWriteFromDocx, OfficePdfWriteFromHtml, OfficeXlsxRead, OfficeXlsxReadCsv,
            OfficeXlsxWrite,
        },
    },
    integrations::kind::{AgentToolContext, Contribution, IntegrationKind, KindListing},
    schema::{Integration, IntegrationFamily},
};

pub const ID: &str = "office";
/// The name of the integration seeded on every agent.
pub const DEFAULT_NAME: &str = "Office";

pub struct OfficeKind;

impl IntegrationKind for OfficeKind {
    fn id(&self) -> &'static str {
        ID
    }

    fn required_flag(&self) -> Option<&'static str> {
        Some("addon-documents")
    }

    fn family(&self) -> IntegrationFamily {
        IntegrationFamily::Addon
    }

    fn listing(&self) -> KindListing {
        KindListing {
            name: "Office".into(),
            description: "Read and create Word, Excel and PDF files: Markdown, typed cells, CSV previews, PDF pages and conversions".into(),
            icon: "office".into(),
            fields: vec![],
        }
    }

    /// No settings: `{}` and null are both fine.
    fn validate(&self, _name: &str, settings: &Value) -> Result<(), String> {
        match settings {
            Value::Null => Ok(()),
            Value::Object(map) if map.is_empty() => Ok(()),
            _ => Err("the Office addon has no settings".into()),
        }
    }

    fn contribute(&self, _integration: &Integration, ctx: &AgentToolContext) -> Contribution {
        let (storage, file_manager) = (ctx.storage.clone(), ctx.file_manager.clone());
        Contribution {
            native: VizierToolSet::new()
                .tool(OfficeDocxRead { storage: storage.clone(), file_manager: file_manager.clone() })
                .tool(OfficeXlsxRead { storage: storage.clone(), file_manager: file_manager.clone() })
                .tool(OfficeXlsxReadCsv { storage: storage.clone(), file_manager: file_manager.clone() })
                .tool(OfficeDocxWrite { storage: storage.clone(), file_manager: file_manager.clone() })
                .tool(OfficeXlsxWrite { storage: storage.clone(), file_manager: file_manager.clone() })
                .tool(OfficePdfRead { storage: storage.clone(), file_manager: file_manager.clone() })
                .tool(OfficePdfRenderPage { storage: storage.clone(), file_manager: file_manager.clone() })
                .tool(OfficePdfWriteFromHtml { storage: storage.clone(), file_manager: file_manager.clone() })
                .tool(OfficePdfWriteFromDocx { storage, file_manager }),
            mcp: None,
            addon: Some(ID.into()),
            hooks: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn it_has_no_settings() {
        assert!(OfficeKind.listing().fields.is_empty());
        assert!(OfficeKind.missing(&json!({})).is_empty());
        assert!(OfficeKind.missing(&Value::Null).is_empty());
        assert!(OfficeKind.validate("office", &json!({})).is_ok());
        assert!(OfficeKind.validate("office", &Value::Null).is_ok());
        assert!(OfficeKind.validate("office", &json!({"x": 1})).is_err());
    }

    #[test]
    fn its_catalogue_text_covers_every_format() {
        let description = OfficeKind.listing().description;
        for format in ["Word", "Excel", "PDF"] {
            assert!(description.contains(format), "{description}");
        }
    }
}
