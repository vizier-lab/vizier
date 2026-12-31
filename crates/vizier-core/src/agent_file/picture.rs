//! An agent's own picture in its file. An uploaded one is held inline as a data URL, since its
//! address means nothing on another install, and is an upload again once imported.

use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::dependencies::VizierDependencies;
use crate::file_manager::upload_id_of;

/// A larger one stays behind: the definition is a text file that is meant to be read.
const MAX_BYTES: usize = 8 << 20;

/// The kinds a face can be, by how their bytes start.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("webp"),
        _ => None,
    }
}

/// The picture as the file holds it: an upload inline, one on the web by its address. `None` when
/// there is none, or it can't go along.
pub async fn outgoing(deps: &VizierDependencies, agent_id: &str, url: Option<&str>) -> Option<String> {
    let url = url?;
    let Some(file_id) = upload_id_of(url) else { return travels(url).then(|| url.to_string()) };
    let bytes = match deps.file_manager.get(file_id).await {
        Ok((_, bytes)) => bytes,
        Err(e) => {
            tracing::warn!(agent_id, "the agent's picture can't be read and is not exported: {e}");
            return None;
        }
    };
    match kind(&bytes) {
        Some(kind) if bytes.len() <= MAX_BYTES => Some(format!("data:image/{kind};base64,{}", STANDARD.encode(&bytes))),
        _ => {
            tracing::warn!(agent_id, bytes = bytes.len(), "the agent's picture is too large or no known image, and is not exported");
            None
        }
    }
}

/// A picture already held inline, or one on the web; never another address of this install.
fn travels(url: &str) -> bool {
    url.starts_with("data:") || ((url.starts_with("https://") || url.starts_with("http://")) && !url.contains("/api/v1/"))
}

/// The name and bytes to store a picture held inline under. `None` leaves the address as it is.
pub fn incoming(url: &str) -> Option<(String, Vec<u8>)> {
    let (_, encoded) = url.strip_prefix("data:image/")?.split_once(";base64,")?;
    let bytes = STANDARD.decode(encoded.trim()).ok()?;
    Some((format!("avatar.{}", kind(&bytes)?), bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_picture_held_inline_is_stored() {
        let png = STANDARD.encode(b"\x89PNG\r\n\x1a\nrest");
        let (name, bytes) = incoming(&format!("data:image/png;base64,{png}")).unwrap();
        assert_eq!((name.as_str(), bytes.as_slice()), ("avatar.png", &b"\x89PNG\r\n\x1a\nrest"[..]));
        // Named an image, but it is none.
        assert!(incoming(&format!("data:image/png;base64,{}", STANDARD.encode("<html>"))).is_none());
        assert!(incoming("data:image/png;base64,***").is_none());
        assert!(incoming("https://example.com/pele.png").is_none());
    }

    #[test]
    fn an_address_of_this_install_never_travels() {
        assert!(travels("https://example.com/pele.png"));
        assert!(!travels("/api/v1/agents/pele/avatar"));
        assert!(!travels("https://vizier.example/api/v1/files/abc"));
    }
}
