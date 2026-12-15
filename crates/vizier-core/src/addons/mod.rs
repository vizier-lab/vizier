//! Optional addons that carry their own settings and tools.
//!
//! The Google Workspace addon lives behind `addon-google-workspace`; everything Google-specific
//! stays inside that module, and the integration kind in `integrations/kinds/google_workspace.rs`
//! is the only engine-facing entry point.

#[cfg(feature = "addon-google-workspace")]
pub mod google_workspace;
