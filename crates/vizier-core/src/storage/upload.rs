//! Who an upload belongs to: the person who sent it, the conversations it was put in, the
//! agents that wear it as their picture and whether it is a person's photo. `service::files::may_read` decides from this.

use anyhow::Result;

use crate::schema::{AgentId, VizierSession};
use crate::storage::VizierStorage;

/// Everything that can let a person read one upload.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UploadAccess {
    /// The id of the person who uploaded it, when a person did.
    pub owner: Option<String>,
    /// The conversations it is or was in. A conversation keeps its link for as long as the
    /// upload exists.
    pub sessions: Vec<VizierSession>,
    /// The agents whose picture it is.
    pub faces: Vec<AgentId>,
    /// It is somebody's profile photo, which everyone signed in may see.
    pub person_photo: bool,
}

/// Conversation links are not written here: storage makes them in the same transaction as the
/// session file, message or recording that puts the upload in a conversation.
#[async_trait::async_trait]
pub trait UploadStorage {
    async fn set_upload_owner(&self, file_id: &str, user_id: &str) -> Result<()>;

    async fn upload_access(&self, file_id: &str) -> Result<UploadAccess>;

    /// Drop what is known of an upload whose bytes are gone.
    async fn forget_upload(&self, file_id: &str) -> Result<()>;
}

#[async_trait::async_trait]
impl UploadStorage for VizierStorage {
    async fn set_upload_owner(&self, file_id: &str, user_id: &str) -> Result<()> {
        self.0.set_upload_owner(file_id, user_id).await
    }

    async fn upload_access(&self, file_id: &str) -> Result<UploadAccess> {
        self.0.upload_access(file_id).await
    }

    async fn forget_upload(&self, file_id: &str) -> Result<()> {
        self.0.forget_upload(file_id).await
    }
}
