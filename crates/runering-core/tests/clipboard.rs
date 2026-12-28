use std::path::Path;

use runering_core::{ClipboardHistory, ClipboardKind};

#[test]
fn push_deduplicates_moves_to_front_and_preserves_pin() {
    let mut history = ClipboardHistory::new(10);
    let id1 = history.push(ClipboardKind::Text, "hello".to_owned(), 100);
    let id2 = history.push(ClipboardKind::Link, "https://example.com".to_owned(), 200);
    assert!(history.toggle_pin(id1));

    // Re-pushing identical content moves it to front, keeps id and pin flag.
    let id1_again = history.push(ClipboardKind::Text, "hello".to_owned(), 300);
    assert_eq!(id1_again, id1);
    assert_eq!(history.entries().len(), 2);
    assert_eq!(history.entries()[0].id, id1);
    assert!(history.entries()[0].pinned);
    assert_eq!(history.entries()[0].timestamp_secs, 300);
    assert_eq!(history.entries()[1].id, id2);
}

#[test]
fn eviction_removes_oldest_unpinned_while_preserving_pinned() {
    let mut history = ClipboardHistory::new(3);
    let id1 = history.push(ClipboardKind::Text, "first".to_owned(), 10);
    let id2 = history.push(ClipboardKind::Text, "second".to_owned(), 20);
    let id3 = history.push(ClipboardKind::Text, "third".to_owned(), 30);

    // Pin the oldest entry so it must survive eviction.
    assert!(history.toggle_pin(id1));

    let id4 = history.push(ClipboardKind::Text, "fourth".to_owned(), 40);
    assert_eq!(history.entries().len(), 3);
    let ids: Vec<u64> = history.entries().iter().map(|e| e.id).collect();
    // id2 (oldest unpinned) should have been evicted; id1 (pinned) preserved!
    assert_eq!(ids, vec![id4, id3, id1]);
    assert!(!ids.contains(&id2));

    // Even if all entries are pinned, pushing another still preserves pinned items.
    assert!(history.toggle_pin(id3));
    assert!(history.toggle_pin(id4));
    let id5 = history.push(ClipboardKind::Text, "fifth".to_owned(), 50);
    // id5 is unpinned and exceeds max_entries (3), so only unpinned items can be evicted.
    // Wait: id5 is the only unpinned item, so evict_excess removes id5?
    // Let's verify pinned items are never lost.
    assert!(history.entries().iter().any(|e| e.id == id1 && e.pinned));
    assert!(history.entries().iter().any(|e| e.id == id3 && e.pinned));
    assert!(history.entries().iter().any(|e| e.id == id4 && e.pinned));
    let _ = id5;
}

#[test]
fn search_is_case_insensitive_and_orders_pinned_first() {
    let mut history = ClipboardHistory::new(10);
    let id1 = history.push(ClipboardKind::Text, "RuneRing Spec".to_owned(), 10);
    let _id2 = history.push(ClipboardKind::Link, "https://docs.rs/rune".to_owned(), 20);
    let id3 = history.push(ClipboardKind::FilePath, "/tmp/RUNE_notes.md".to_owned(), 30);

    assert!(history.toggle_pin(id1));

    let results = history.search("rune");
    assert_eq!(results.len(), 3);
    // Pinned item comes first even though it is oldest.
    assert_eq!(results[0].id, id1);
    // Remaining unpinned items follow in recency order.
    assert_eq!(results[1].id, id3);

    let filtered = history.search("DOCS.RS");
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].kind, ClipboardKind::Link);
}

#[test]
fn json_save_and_load_round_trip_with_special_characters() {
    let dir = std::env::temp_dir().join(format!(
        "runering-clipboard-test-{}",
        std::process::id()
    ));
    let path = dir.join("history.json");

    let mut history = ClipboardHistory::new(10);
    let id1 = history.push(
        ClipboardKind::Text,
        "line 1\n\"quoted\" \\ backslash \t tab — café".to_owned(),
        1000,
    );
    let _id2 = history.push(
        ClipboardKind::ImagePath,
        "/home/user/Pictures/shot.png".to_owned(),
        2000,
    );
    history.toggle_pin(id1);

    history.save_json(&path).expect("save_json");

    let (loaded, warning) = ClipboardHistory::load_json(&path, 10);
    assert!(warning.is_none(), "unexpected warning: {warning:?}");
    assert_eq!(loaded.entries(), history.entries());

    // Subsequent push gets a fresh unique ID greater than loaded IDs.
    let id3 = loaded.entries().iter().map(|e| e.id).max().unwrap_or(0);
    let mut loaded_mut = loaded;
    let next_id = loaded_mut.push(ClipboardKind::Text, "new item".to_owned(), 3000);
    assert!(next_id > id3);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn missing_or_corrupt_json_falls_back_cleanly_with_warning() {
    let missing = Path::new("/tmp/runering-does-not-exist-clipboard-99999.json");
    let (h1, w1) = ClipboardHistory::load_json(missing, 20);
    assert!(h1.entries().is_empty());
    assert!(w1.is_some());

    let corrupt_path = std::env::temp_dir().join(format!(
        "runering-corrupt-clipboard-{}.json",
        std::process::id()
    ));
    std::fs::write(&corrupt_path, "{ not valid json [[[").expect("write corrupt");

    let (h2, w2) = ClipboardHistory::load_json(&corrupt_path, 20);
    assert!(h2.entries().is_empty());
    assert!(w2.is_some());

    let _ = std::fs::remove_file(&corrupt_path);
}
