use engine_api::Assets;

struct Sound(u32);
struct Song(u32);

engine_api::asset!(Sound, "test.sound");
engine_api::asset!(Song, "test.song");

#[test]
fn assets_are_found_by_type_and_name() {
    let mut assets = Assets::default();
    assets.insert("intro", Sound(1));
    assets.insert("intro", Song(2));
    assert_eq!(assets.get::<Sound>("intro").unwrap().0, 1);
    assert_eq!(assets.get::<Song>("intro").unwrap().0, 2);
    assert!(assets.get::<Sound>("outro").is_none());
    assert!(assets.remove::<Sound>("intro"));
    assert!(!assets.remove::<Sound>("intro"));
    assert!(assets.get::<Song>("intro").is_some());
}

#[test]
fn a_replaced_asset_has_another_revision() {
    let mut assets = Assets::default();
    assets.insert("intro", Sound(1));
    let (_, first) = assets.get_with_revision::<Sound>("intro").unwrap();
    assets.insert("other", Sound(2));
    let (_, same) = assets.get_with_revision::<Sound>("intro").unwrap();
    assert_eq!(same, first);
    assets.insert("intro", Sound(3));
    let (sound, second) = assets.get_with_revision::<Sound>("intro").unwrap();
    assert_eq!(sound.0, 3);
    assert_ne!(second, first);
}

#[test]
fn an_edited_asset_keeps_its_origin() {
    let mut assets = Assets::default();
    assets.insert("intro", Sound(1));
    let (_, first) = assets.get_with_revision::<Sound>("intro").unwrap();
    assert_eq!(assets.origin::<Sound>("intro"), Some(first));
    let old = assets.edit("intro", |sound: &mut Sound| {
        std::mem::replace(&mut sound.0, 2)
    });
    assert_eq!(old, Some(1));
    let (sound, second) = assets.get_with_revision::<Sound>("intro").unwrap();
    assert_eq!(sound.0, 2);
    assert_ne!(second, first);
    assert_eq!(assets.origin::<Sound>("intro"), Some(first));
    assets.insert("intro", Sound(3));
    assert_ne!(assets.origin::<Sound>("intro"), Some(first));
    assert_eq!(assets.edit("outro", |_: &mut Sound| ()), None);
}

#[test]
fn two_worlds_never_share_a_revision() {
    let revision = || {
        let mut assets = Assets::default();
        assets.insert("intro", Sound(1));
        assets.get_with_revision::<Sound>("intro").unwrap().1
    };
    assert_ne!(revision(), revision());
}

mod rebuilt {
    /// Same type as `Sound` for the engine, as a plugin built later would see it.
    pub struct Sound;
    engine_api::asset!(Sound, "test.sound");
}

#[test]
fn an_asset_from_another_build_is_ignored() {
    let mut assets = Assets::default();
    assets.insert("intro", Sound(1));
    assert!(assets.get::<rebuilt::Sound>("intro").is_none());
    assets.insert("intro", rebuilt::Sound);
    assert!(assets.get::<Sound>("intro").is_none());
}
