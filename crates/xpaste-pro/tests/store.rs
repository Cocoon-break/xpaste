#![cfg(feature = "mas-store")]

use xpaste_pro::{Kind, Line, LineError, NewNote, Pro, store_products, store_replace};

#[test]
fn only_native_snapshots_unlock_new_notes() {
    let dir = std::env::temp_dir().join(format!("xpaste-store-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let major = env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap();
    let (buy, trial) = store_products();
    let fake = serde_json::json!({"transactions": [[buy, 0]], "trial_start": 0}).to_string();
    for name in ["pro.json", "store.json"] {
        std::fs::write(dir.join(name), &fake).unwrap();
    }
    let mut line = Line::open(&dir, 0, major, || panic!("unexpected hardware ID lookup"));
    let note = NewNote {
        kind: Kind::Text,
        body: "a".into(),
        title: None,
        memo: None,
        size: None,
        file_kind: None,
        duration_sec: None,
        paths: vec![],
        record_id: None,
        source: None,
        image_from: None,
    };
    assert!(matches!(line.status(0), Pro::NotStarted));
    assert_eq!(line.check_add(&note, 0), Err(LineError::Expired));

    store_replace(vec![(trial, 0)]);
    assert!(matches!(line.status(0), Pro::Trial { .. }));
    assert_eq!(line.check_add(&note, 0), Ok(()));
    assert_eq!(line.check_add(&note, i64::MAX), Err(LineError::Expired));

    store_replace(vec![(buy, 0)]);
    assert!(matches!(line.status(1), Pro::Purchased { .. }));
    let saved = line.add(note.clone(), None, 1).unwrap();
    store_replace(vec![]);
    assert!(matches!(line.status(2), Pro::NotStarted));
    assert_eq!(line.check_add(&note, 2), Err(LineError::Expired));
    assert_eq!(line.notes()[0].id, saved.id);
    assert!(line.remove(saved.id).is_ok());
    for name in ["pro.json", "store.json"] {
        assert_eq!(std::fs::read_to_string(dir.join(name)).unwrap(), fake);
    }
    std::fs::remove_dir_all(dir).unwrap();
}
