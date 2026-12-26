//! Files on a cluster: whichever node stores or reads one, it is stored once and nothing is
//! left behind.
#![cfg(unix)]

use base64::Engine;
use vizier_core::auth::AuthMethod;
use vizier_core::schema::{VizierAttachment, VizierAttachmentContent};
use vizier_core::service::{Services, files};
use vizier_core::storage::blob::BlobKey;
use vizier_core::storage::user::UserStorage;
use vizier_fleet::testing::Harness;

const FILES: usize = 100;

/// The nodes of a real cluster share one bucket; these get the harness's folders.
fn share_files(harness: &Harness, node_id: &str) {
    let node = harness.node_config(node_id).expect("config").workspace;
    for folder in ["uploads", "staging"] {
        let shared = std::path::Path::new(&harness.config.workspace).join(folder);
        std::fs::create_dir_all(&shared).expect("folder");
        std::os::unix::fs::symlink(&shared, std::path::Path::new(&node).join(folder)).expect("link");
    }
}

async fn stored(harness: &Harness, prefix: &str) -> usize {
    harness.blobs.list(&BlobKey::new(prefix).expect("key")).await.expect("listed").len()
}

#[tokio::test(flavor = "multi_thread")]
async fn files_sent_and_read_on_any_node_are_stored_once() {
    let harness = Harness::new().await.expect("harness");
    let role = harness.storage.create_role("owner", vec![], true).await.expect("role");
    let user = harness.storage.create_user("ana", "", &role.role_id).await.expect("user");
    for node in ["gw-a", "gw-b", "w1"] {
        share_files(&harness, node);
    }
    let a = harness.start_gateway_http("gw-a").await.expect("gateway a");
    let b = harness.start_gateway_http("gw-b").await.expect("gateway b");
    let worker = harness.start_worker("w1").await.expect("worker");
    let nodes = [a.runtime(), b.runtime(), worker.runtime()].map(|r| Services::new(r.deps().clone()));
    let who = nodes[0].principal_for(&user.user_id, AuthMethod::Jwt).await.expect("principal");

    let sent = (0..FILES).map(|n| {
        let (node, who) = (&nodes[n % nodes.len()], &who);
        async move {
            let body = base64::engine::general_purpose::STANDARD.encode(format!("file {n}"));
            files::upload(node, who, &body, format!("f{n}.txt")).await
        }
    });
    let sent = futures::future::join_all(sent).await;
    let failed: Vec<_> = sent.iter().filter_map(|r| r.as_ref().err()).map(|e| e.message().to_string()).collect();
    assert!(failed.is_empty(), "{} of {FILES} uploads failed: {:?}", failed.len(), failed.first());

    // Each is read on a node other than the one that stored it.
    let read = sent.iter().enumerate().map(|(n, file)| {
        let deps = nodes[(n + 1) % nodes.len()].deps();
        let url = file.as_ref().map(|f| f.url.clone()).unwrap_or_default();
        async move {
            let attachment = VizierAttachment {
                filename: format!("f{n}.txt"),
                content: VizierAttachmentContent::Local(url),
            };
            deps.file_manager.resolve(&attachment).await
        }
    });
    for (n, bytes) in futures::future::join_all(read).await.into_iter().enumerate() {
        assert_eq!(bytes.expect("read").1, format!("file {n}").into_bytes());
    }

    assert_eq!(stored(&harness, "uploads").await, FILES, "one object for each file");
    assert_eq!(stored(&harness, "staging").await, 0, "nothing is left staged");
    drop(nodes);
    a.into_runtime().shutdown().await.expect("shutdown");
    b.into_runtime().shutdown().await.expect("shutdown");
    worker.shutdown().await.expect("shutdown");
}
