use super::*;
use crate::encryption::SecretCipher;
use crate::schema::{EventAction, EventDraft, Integration, IntegrationFamily, Requester};
use crate::storage::integration::IntegrationStorage;
use crate::storage::sql::{SqlStore, SqlitePool};
use crate::tests_support::test_store;
use crate::storage::sqlite::SqlStorage;

fn event(action: EventAction) -> EventDraft {
    EventDraft {
        actor: Requester::User("admin".into()),
        action,
        fields: vec![],
        session: None,
    }
}

/// A backend on a fresh database holding the integration `wa-1`, and a connection to read it raw.
async fn backend() -> (DeviceBackend, SqlStore, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let raw = test_store(|| {
        let conn = SqlStorage::open_connection(dir.path().to_str().unwrap()).unwrap();
        SqlStore::new(Arc::new(SqlitePool::new(conn)))
    });
    let sql = SqlStorage::with_secrets(
        raw.clone(),
        SecretCipher::from_key_for_test([7; 32]),
        Arc::new(crate::integrations::IntegrationKinds::builtin()),
    );
    let integration = Integration {
        id: "wa-1".into(),
        kind: "whatsapp".into(),
        family: IntegrationFamily::Channel,
        name: "wa".into(),
        settings: serde_json::json!({"phone_number": "15551234567"}),
        enabled: true,
        creator: None,
        agents: vec![],
        created_at: crate::time::now(),
        updated_at: crate::time::now(),
        global: false,
        secret_values: Default::default(),
    };
    sql.save_integration(&integration, Some("a"), &[event(EventAction::Created)])
        .await
        .unwrap();
    let storage = Arc::new(VizierStorage::new(sql));
    (DeviceBackend::new(storage, "wa-1"), raw, dir)
}

#[tokio::test]
async fn a_device_survives_a_reload_with_its_keys() {
    let (store, _raw, _dir) = backend().await;
    assert!(!store.exists().await.unwrap());
    store.create().await.unwrap();
    let first = store.load().await.unwrap().unwrap();
    store.create().await.unwrap();
    let again = store.load().await.unwrap().unwrap();
    assert_eq!(first.registration_id, again.registration_id);
    assert_eq!(first.adv_secret_key, again.adv_secret_key);
    assert_eq!(first.device_props.os, again.device_props.os);
}

#[tokio::test]
async fn values_are_sealed_at_rest() {
    let (store, raw, _dir) = backend().await;
    store.put_session("628@s.whatsapp.net", b"ratchet").await.unwrap();
    let stored: String = raw
        .lock()
        .unwrap()
        .query_row("SELECT value FROM whatsapp_store", [], |row| row.get(0))
        .unwrap();
    assert!(SecretCipher::is_protected(&stored), "{stored}");
    assert_eq!(
        store.get_session("628@s.whatsapp.net").await.unwrap().unwrap(),
        Bytes::from_static(b"ratchet")
    );
}

#[tokio::test]
async fn compound_items_stay_in_their_group() {
    let (store, _raw, _dir) = backend().await;
    store
        .set_sender_key_status("a@g.us", &[("d1", true), ("d2", false)])
        .await
        .unwrap();
    store
        .set_sender_key_status("b@g.us", &[("d1", true)])
        .await
        .unwrap();
    store.delete_sender_key_device_rows(&["d1"]).await.unwrap();
    assert_eq!(
        store.get_sender_key_devices("a@g.us").await.unwrap(),
        [("d2".to_string(), false)]
    );
    assert!(store.get_sender_key_devices("b@g.us").await.unwrap().is_empty());
}

#[tokio::test]
async fn a_sent_message_is_taken_once_and_secrets_never_shorten() {
    let (store, _raw, _dir) = backend().await;
    store.store_sent_message("c", "m", b"payload").await.unwrap();
    assert_eq!(
        store.take_sent_message("c", "m").await.unwrap().as_deref(),
        Some(&b"payload"[..])
    );
    assert_eq!(store.take_sent_message("c", "m").await.unwrap(), None);

    let entry = |expires_at, message_ts| MsgSecretEntry {
        chat: "c".into(),
        sender: "s".into(),
        msg_id: "m".into(),
        secret: [1; 32],
        expires_at,
        message_ts,
    };
    store.put_msg_secrets(vec![entry(100, 5), entry(50, 0)]).await.unwrap();
    assert_eq!(store.delete_expired_msg_secrets(99).await.unwrap(), 0);
    assert_eq!(
        store.get_msg_secret_with_ts("c", "s", "m").await.unwrap().unwrap().1,
        5
    );
    assert_eq!(store.delete_expired_msg_secrets(100).await.unwrap(), 1);
}

#[tokio::test]
async fn deleting_the_connection_removes_the_keys_and_refuses_new_ones() {
    let (store, raw, _dir) = backend().await;
    store.put_session("x", b"one").await.unwrap();
    store
        .storage
        .delete_integration("wa-1", &event(EventAction::Deleted))
        .await
        .unwrap();
    let left: i64 = raw
        .lock()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM whatsapp_store", [], |row| row.get(0))
        .unwrap();
    assert_eq!(left, 0);
    assert!(store.put_session("x", b"two").await.is_err());
}

crate::postgres_tests!(
    a_device_survives_a_reload_with_its_keys,
    values_are_sealed_at_rest,
    compound_items_stay_in_their_group,
    a_sent_message_is_taken_once_and_secrets_never_shorten,
    deleting_the_connection_removes_the_keys_and_refuses_new_ones,
);
