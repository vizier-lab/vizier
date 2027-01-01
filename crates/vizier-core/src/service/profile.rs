//! The signed-in person's own profile: how others see them, what agents are told about them, and
//! their other names.

use serde::{Deserialize, Serialize};

use crate::{
    auth::Principal,
    service::{ServiceError, Services, people, profile_photo, users::fail},
    storage::user::{Look, ProfilePatch, UserProfile, UserStorage},
};

pub const MAX_NAME: usize = 60;
pub const MAX_BIO: usize = 120;
pub const MAX_NOTES: usize = 2_000;

pub async fn get(services: &Services, principal: &Principal) -> Result<UserProfile, ServiceError> {
    let profile = services
        .deps()
        .storage
        .get_user_profile(&principal.user_id)
        .await
        .map_err(|e| fail("Failed to get profile", e))?;
    Ok(profile.unwrap_or_else(|| UserProfile::blank(&principal.user_id)))
}

/// Which face is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "utoipa", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum AvatarKind {
    Drawn,
    Photo,
}

/// What to change: `None` keeps the stored value.
#[derive(Default)]
pub struct ProfileChanges {
    pub discord_id: Option<String>,
    pub discord_username: Option<String>,
    pub telegram_id: Option<String>,
    pub telegram_username: Option<String>,
    pub alias: Option<Vec<String>>,
    /// Empty clears, as for `bio` and `notes`.
    pub display_name: Option<String>,
    pub bio: Option<String>,
    pub notes: Option<String>,
    pub look: Option<Look>,
    /// `Drawn` deletes the photo.
    pub avatar: Option<AvatarKind>,
    /// The caller's own upload to make the photo of.
    pub photo_upload: Option<String>,
    /// The new account's first step is answered.
    pub welcome_done: bool,
}

/// A platform account is connected with `/connect`, never typed in, so a new value for any of
/// the four old fields is refused (#82). `None` keeps what is stored; removing an old value is
/// `service::platform_links::clear_unverified`.
fn refuse_hand_typed(changes: &ProfileChanges) -> Result<(), ServiceError> {
    let typed = [
        &changes.discord_id,
        &changes.discord_username,
        &changes.telegram_id,
        &changes.telegram_username,
    ]
    .into_iter()
    .any(Option::is_some);
    if typed {
        return Err(refuse("connect_required", "Connect accounts with /connect on Discord or Telegram."));
    }
    Ok(())
}

fn refuse(code: &str, message: impl Into<String>) -> ServiceError {
    ServiceError::Invalid { status: 422, message: message.into(), code: Some(code.into()) }
}

/// Characters that reorder or hide the text around them. Joiners stay: emoji and several scripts
/// need them.
fn is_hidden(c: char) -> bool {
    matches!(
        c,
        '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{feff}'
    )
}

/// `text` as it is stored: trimmed and without control characters; `None` when nothing is left.
/// Too long is refused, never cut.
fn clean(text: &str, what: &str, max: usize, lines: bool) -> Result<Option<String>, ServiceError> {
    let text = text.replace("\r\n", "\n");
    let kept: String = text
        .chars()
        .filter_map(|c| match c {
            '\n' | '\r' | '\u{2028}' | '\u{2029}' | '\u{85}' => Some(if lines { '\n' } else { ' ' }),
            '\t' => Some(if lines { '\t' } else { ' ' }),
            c if c.is_control() || is_hidden(c) => None,
            c => Some(c),
        })
        .collect();
    let kept = kept.trim_matches(|c: char| c.is_whitespace() || matches!(c, '\u{200c}' | '\u{200d}'));
    if kept.chars().count() > max {
        return Err(refuse("too_long", format!("{what} can have at most {max} characters.")));
    }
    Ok((!kept.is_empty()).then(|| kept.to_string()))
}

fn check_look(look: &Look) -> Result<(), ServiceError> {
    let part = |name: &str| {
        let letters = name.trim_end_matches(|c: char| c.is_ascii_digit());
        name.len() <= 24 && !letters.is_empty() && letters.chars().all(|c| c.is_ascii_lowercase())
    };
    let color = |value: &str| {
        value.strip_prefix('#').is_some_and(|hex| hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()))
    };
    let needed = [&look.hair, &look.eyes, &look.eyebrows, &look.mouth, &look.head, &look.nose];
    let extras = [&look.glasses, &look.beard, &look.earrings, &look.freckles, &look.hair_accessories];
    let ok = needed.into_iter().chain(extras.into_iter().flatten()).all(|name| part(name))
        && [&look.ground, &look.hair_color, &look.skin].into_iter().all(|value| color(value));
    if ok { Ok(()) } else { Err(refuse("bad_look", "The drawn face is not valid.")) }
}

/// Save `changes`, all or nothing: a refused one leaves everything as it was.
pub async fn update(
    services: &Services,
    principal: &Principal,
    changes: ProfileChanges,
) -> Result<UserProfile, ServiceError> {
    refuse_hand_typed(&changes)?;
    let text = |value: &Option<String>, what, max, lines| {
        value.as_deref().map(|value| clean(value, what, max, lines)).transpose()
    };
    let mut patch = ProfilePatch {
        display_name: text(&changes.display_name, "A name", MAX_NAME, false)?,
        bio: text(&changes.bio, "A bio", MAX_BIO, false)?,
        notes: text(&changes.notes, "Notes", MAX_NOTES, true)?,
        alias: changes.alias,
        look: changes.look,
        welcome: changes.welcome_done.then_some(false),
        ..Default::default()
    };
    if let Some(look) = &patch.look {
        check_look(look)?;
    }
    let made = match (changes.avatar, &changes.photo_upload) {
        (Some(AvatarKind::Drawn), Some(_)) => {
            return Err(ServiceError::invalid("a drawn avatar takes no photo"));
        }
        (Some(AvatarKind::Drawn), None) => {
            patch.photo = Some(None);
            None
        }
        (_, Some(upload)) => {
            let made = profile_photo::make(services, principal, upload).await?;
            patch.photo = Some(Some(made.clone()));
            Some(made)
        }
        (Some(AvatarKind::Photo), None) => {
            if get(services, principal).await?.photo.is_none() {
                return Err(profile_photo::not_found());
            }
            None
        }
        (None, None) => None,
    };

    let change = match services.deps().storage.change_user_profile(&principal.user_id, patch).await {
        Ok(change) => change,
        Err(e) => {
            if let Some(made) = made {
                profile_photo::discard(services, &made).await;
            }
            return Err(fail("Failed to update profile", e));
        }
    };
    let (before, after) = (change.before, change.after);
    if let Some(old) = &before.photo
        && after.photo.as_ref() != Some(old)
    {
        profile_photo::discard(services, old).await;
    }
    if let Some(upload) = &changes.photo_upload {
        profile_photo::discard_source(services, upload).await;
    }
    let seen = |p: &UserProfile| (p.display_name.clone(), p.bio.clone(), p.look.clone(), p.photo.clone());
    if seen(&before) != seen(&after) {
        people::changed(services, &principal.user_id);
    }
    Ok(after)
}

/// Ask a new account's person for a name and a face when they first sign in. An account whose
/// mark cannot be written works all the same.
pub async fn welcome(storage: &crate::storage::VizierStorage, user_id: &str) {
    let patch = ProfilePatch { welcome: Some(true), ..Default::default() };
    if let Err(e) = storage.change_user_profile(user_id, patch).await {
        tracing::warn!("could not mark a new account for its first step: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        auth::AuthMethod,
        config::VizierConfig,
        storage::{upload::UploadStorage, user::User},
        transport::InboxEvent,
    };

    fn look() -> Look {
        Look {
            hair: "variant01".into(),
            eyes: "variant02".into(),
            eyebrows: "variant03".into(),
            mouth: "happy01".into(),
            head: "variant01".into(),
            nose: "variant01".into(),
            glasses: None,
            beard: None,
            earrings: None,
            freckles: None,
            hair_accessories: Some("flowers".into()),
            ground: "#e4e4e7".into(),
            hair_color: "#000000".into(),
            skin: "#ffffff".into(),
        }
    }

    async fn world() -> (Services, Principal, Principal, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let deps = crate::dependencies::VizierDependencies::new(VizierConfig {
            workspace: dir.path().to_string_lossy().to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
        let s = Services::new(deps);
        let (root, _) = crate::service::setup::first_user(&s, "root", "password1").await.unwrap();
        let root = s.principal_for(&root.user_id, AuthMethod::Jwt).await.unwrap();
        let (ana, _): (User, _) = crate::service::users::create(&s, &root, "ana", "password1", None).await.unwrap();
        let ana = s.principal_for(&ana.user_id, AuthMethod::Jwt).await.unwrap();
        (s, root, ana, dir)
    }

    fn picture(side: u32) -> Vec<u8> {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::from_pixel(side, side, image::Rgb([9, 99, 199]))
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    async fn upload(s: &Services, who: &Principal, bytes: Vec<u8>) -> String {
        let id = s.deps().file_manager.upload("me.png", bytes).await.unwrap().id;
        s.deps().storage.set_upload_owner(&id, &who.user_id).await.unwrap();
        id
    }

    #[test]
    fn text_is_cleaned_and_never_cut() {
        let one = |t: &str| clean(t, "A name", 10, false);
        assert_eq!(one("  Rina\n H\u{202e}\u{0} ").unwrap().as_deref(), Some("Rina  H"));
        assert_eq!(one(" \u{200b}\u{200d} ").unwrap(), None);
        assert_eq!(one("👩\u{200d}💻").unwrap().as_deref(), Some("👩\u{200d}💻"));
        assert!(one("é".repeat(10).as_str()).is_ok());
        let long = one("é".repeat(11).as_str()).unwrap_err();
        assert_eq!((long.status(), long.code()), (422, Some("too_long")));
        assert!(long.message().contains("10"));
        assert_eq!(clean("a\r\nb\tc", "Notes", 10, true).unwrap().as_deref(), Some("a\nb\tc"));
    }

    #[test]
    fn only_the_form_of_a_face_is_checked() {
        assert!(check_look(&look()).is_ok());
        assert!(check_look(&Look { hair: "fromthefuture99".into(), ..look() }).is_ok());
        for bad in [
            Look { hair: "".into(), ..look() },
            Look { hair: "12".into(), ..look() },
            Look { eyes: "Variant01".into(), ..look() },
            Look { glasses: Some("<script>".into()), ..look() },
            Look { mouth: "a".repeat(25), ..look() },
            Look { skin: "red".into(), ..look() },
            Look { ground: "#12345g".into(), ..look() },
        ] {
            assert_eq!(check_look(&bad).unwrap_err().code(), Some("bad_look"));
        }
    }

    #[tokio::test]
    async fn a_refused_field_changes_nothing() {
        let (s, _, ana, _dir) = world().await;
        let both = ProfileChanges {
            display_name: Some("Ana".into()),
            bio: Some("x".repeat(MAX_BIO + 1)),
            ..Default::default()
        };
        assert_eq!(update(&s, &ana, both).await.unwrap_err().code(), Some("too_long"));
        assert!(get(&s, &ana).await.unwrap().display_name.is_none());

        let saved = ProfileChanges { display_name: Some("Ana".into()), look: Some(look()), ..Default::default() };
        update(&s, &ana, saved).await.unwrap();
        let cleared = ProfileChanges { display_name: Some(" ".into()), ..Default::default() };
        let now = update(&s, &ana, cleared).await.unwrap();
        assert!(now.display_name.is_none());
        assert_eq!(now.look, Some(look()));
    }

    #[tokio::test]
    async fn a_photo_is_made_of_the_persons_own_upload_and_replaced_cleanly() {
        let (s, root, ana, _dir) = world().await;
        let files = s.deps().file_manager.clone();
        let photo = |id: &str| ProfileChanges {
            avatar: Some(AvatarKind::Photo),
            photo_upload: Some(id.into()),
            ..Default::default()
        };

        let theirs = upload(&s, &root, picture(128)).await;
        for id in [theirs.as_str(), "nothing-here"] {
            let refused = update(&s, &ana, photo(id)).await.unwrap_err();
            assert_eq!((refused.status(), refused.code()), (422, Some("photo_not_found")));
        }
        let none = ProfileChanges { avatar: Some(AvatarKind::Photo), ..Default::default() };
        assert_eq!(update(&s, &ana, none).await.unwrap_err().code(), Some("photo_not_found"));
        let mut heavy = picture(128);
        heavy.resize(profile_photo::MAX_BYTES as usize + 1, 0);
        let heavy = upload(&s, &ana, heavy).await;
        assert_eq!(update(&s, &ana, photo(&heavy)).await.unwrap_err().status(), 413);
        let text = upload(&s, &ana, b"hello".to_vec()).await;
        assert_eq!(update(&s, &ana, photo(&text)).await.unwrap_err().code(), Some("bad_photo"));
        assert!(get(&s, &ana).await.unwrap().photo.is_none());

        let raw = upload(&s, &ana, picture(128)).await;
        let first = update(&s, &ana, photo(&raw)).await.unwrap().photo.unwrap();
        assert_ne!(first, raw);
        assert!(files.exists(&first).await && !files.exists(&raw).await);

        let raw = upload(&s, &ana, picture(256)).await;
        let second = update(&s, &ana, photo(&raw)).await.unwrap().photo.unwrap();
        assert!(files.exists(&second).await && !files.exists(&first).await);

        let drawn = ProfileChanges { avatar: Some(AvatarKind::Drawn), look: Some(look()), ..Default::default() };
        let now = update(&s, &ana, drawn).await.unwrap();
        assert!(now.photo.is_none() && now.look.is_some());
        assert!(!files.exists(&second).await);

        let raw = upload(&s, &ana, picture(128)).await;
        let last = update(&s, &ana, photo(&raw)).await.unwrap().photo.unwrap();
        crate::service::users::delete(&s, &root, &ana.user_id).await.unwrap();
        assert!(!files.exists(&last).await);
    }

    #[tokio::test]
    async fn a_new_account_is_asked_once() {
        let (s, root, ana, _dir) = world().await;
        assert!(get(&s, &root).await.unwrap().welcome);
        assert!(get(&s, &ana).await.unwrap().welcome);
        let named = ProfileChanges { display_name: Some("Ana".into()), ..Default::default() };
        assert!(update(&s, &ana, named).await.unwrap().welcome, "only an answer ends it");
        let done = ProfileChanges { welcome_done: true, ..Default::default() };
        assert!(!update(&s, &ana, done).await.unwrap().welcome);

        // An account made in storage alone, as the import of old data makes them.
        let role = ana.role.role_id.clone();
        let old = s.deps().storage.create_user("old", "", &role).await.unwrap();
        let old = s.principal_for(&old.user_id, AuthMethod::Jwt).await.unwrap();
        assert!(!get(&s, &old).await.unwrap().welcome);
    }

    #[tokio::test]
    async fn others_hear_of_what_they_can_see_and_not_of_notes() {
        let (s, _, ana, _dir) = world().await;
        let mut events = s.deps().transport.subscribe_inbox_events();
        let notes = ProfileChanges { notes: Some("I am in Jakarta".into()), ..Default::default() };
        update(&s, &ana, notes).await.unwrap();
        let bio = ProfileChanges { bio: Some("Hi.".into()), ..Default::default() };
        update(&s, &ana, bio).await.unwrap();
        let wait = std::time::Duration::from_secs(5);
        let first = tokio::time::timeout(wait, events.recv()).await.unwrap().unwrap();
        assert!(matches!(first, InboxEvent::PersonChanged { user_id } if user_id == ana.user_id));
        assert!(events.try_recv().is_err(), "the notes were announced too");
    }
}
