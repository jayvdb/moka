#![cfg(test)]
//! Tests demonstrating Arc-wrapped key duplication bug during cache updates.
//!
//! When using `Arc<K>` as cache keys, the Arc should be shared between internal
//! structures (Bucket.key and key_hash.key) on first insert. However, during update
//! operations, a new Arc is created for Bucket.key while the old Arc in key_hash.key
//! remains until garbage collection, causing temporary memory duplication and keeping
//! keys alive longer than necessary.

use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

#[cfg(feature = "future")]
use moka::future::Cache as FutureCache;
#[cfg(feature = "sync")]
use moka::sync::Cache;

#[cfg(feature = "future")]
#[tokio::test]
async fn test_key_arc_sharing_on_insert_and_update_future() {
    let cache: FutureCache<Arc<()>, ()> = FutureCache::new(10);
    let key = Arc::new(());

    // Before insert: Arc has 1 strong reference
    assert_eq!(Arc::strong_count(&key), 1, "Before insert");

    // First insert
    cache.insert(key.clone(), ()).await;

    // After first insert:
    // - 1 reference held by `key` variable
    // - 1 reference in Bucket.key
    // - 1 reference in Bucket.maybe_value.info.key_hash.key
    // But if they share the same Arc, we should see only 2 references total
    // (one from `key` variable, one shared between Bucket.key and key_hash.key)
    let count_after_first_insert = Arc::strong_count(&key);
    println!(
        "After first insert: Arc::strong_count = {}",
        count_after_first_insert
    );

    // Second insert (update)
    cache.insert(key.clone(), ()).await;

    // After update:
    // If the bug exists, Bucket.key gets replaced but the old key in
    // key_hash.key is NOT dropped (due to crossbeam-epoch GC), so we'd have:
    // - 1 reference in `key` variable
    // - 1 reference in new Bucket.key
    // - 1 reference in new Bucket.maybe_value.info.key_hash.key
    // - 1 reference in old (not yet GC'd) Bucket.maybe_value.info.key_hash.key
    let count_after_update = Arc::strong_count(&key);
    println!("After update: Arc::strong_count = {}", count_after_update);

    // The key in the issue is that on first insert, both Bucket.key and
    // key_hash.key point to the same Arc. But on update, Bucket.key is replaced
    // with a NEW Arc (clone), while the old ValueEntry with its key_hash.key
    // is not immediately freed due to crossbeam-epoch GC.

    // Verify exact counts
    assert_eq!(
        count_after_first_insert, 2,
        "After first insert: expected 2 refs (local + shared in cache), got {}",
        count_after_first_insert
    );

    assert_eq!(count_after_update, 3,
        "Bug confirmed! After update: expected 3 refs (local + new Bucket.key + old key_hash.key), got {}",
        count_after_update);

    println!(
        "Bug confirmed: Arc count is {} (should be 2 if bug were fixed)",
        count_after_update
    );
}

#[cfg(feature = "sync")]
#[test]
fn test_key_arc_sharing_on_insert_and_update_sync() {
    let cache: Cache<Arc<()>, ()> = Cache::new(10);
    let key = Arc::new(());

    // Before insert: Arc has 1 strong reference
    assert_eq!(Arc::strong_count(&key), 1, "Before insert");

    // First insert
    cache.insert(key.clone(), ());

    // After first insert
    let count_after_first_insert = Arc::strong_count(&key);

    // Second insert (update)
    cache.insert(key.clone(), ());

    // After update
    let count_after_update = Arc::strong_count(&key);

    // Verify exact counts
    assert_eq!(
        count_after_first_insert, 2,
        "After first insert: expected 2 refs (local + shared in cache)"
    );

    assert_eq!(
        count_after_update, 3,
        "After update: expected 3 refs (local + new Bucket.key + old key_hash.key)"
    );
}

#[cfg(feature = "future")]
#[tokio::test]
async fn test_key_arc_cloning_behavior_future() {
    // This test demonstrates the root cause with a large key
    let cache: FutureCache<Arc<Vec<u8>>, ()> = FutureCache::new(10);
    let key = Arc::new(vec![1u8; 1 << 20]); // 1 MB key wrapped in Arc

    // First insert
    cache.insert(key.clone(), ()).await;
    let count_after_first = Arc::strong_count(&key);

    // Second insert (update)
    cache.insert(key.clone(), ()).await;
    let count_after_update = Arc::strong_count(&key);

    // With large keys, we have:
    // - New Bucket.key pointing to a new Arc (references the 1 MB Vec)
    // - Old key_hash.key still pointing to the old Arc (references the same 1 MB Vec)
    // The 1 MB Vec itself is shared (only one copy), but we have two Arc pointers to it
    // This means 2x Arc overhead + the key is kept alive longer than necessary

    assert_eq!(
        count_after_first, 2,
        "After first insert: expected 2 Arc refs"
    );

    assert_eq!(
        count_after_update, 3,
        "After update: expected 3 Arc refs (demonstrates Arc duplication)"
    );
}

#[cfg(feature = "sync")]
#[test]
fn test_demonstrates_arc_cloning_on_bucket_creation() {
    // This test shows that when creating a new Bucket with the same key,
    // we clone the Arc instead of reusing it
    let cache: Cache<Arc<String>, String> = Cache::new(10);
    let key = Arc::new("test_key".to_string());

    // First insert
    cache.insert(key.clone(), "value1".to_string());

    // Update with same key - this creates a new Bucket
    cache.insert(key.clone(), "value2".to_string());

    // Force GC to run
    cache.run_pending_tasks();

    // Try to trigger crossbeam-epoch GC
    for i in 0..100 {
        let temp_key = Arc::new(format!("temp_{}", i));
        cache.insert(temp_key, "temp".to_string());
    }
    cache.run_pending_tasks();

    let count_after_gc = Arc::strong_count(&key);

    assert_eq!(
        count_after_gc, 3,
        "Even after GC attempts, Arc count remains 3"
    );
}

#[cfg(feature = "sync")]
#[test]
fn test_key_stored_in_two_places_detailed() {
    // This test demonstrates the exact claim from issue #473:
    // "The key is stored in two places:
    //  - Bucket<Arc<K>, MiniArc<ValueEntry<K, V>>>.key
    //  - Bucket<Arc<K>, MiniArc<ValueEntry<K, V>>>.maybe_value.info.key_hash.key
    //
    // Both are Arc<K>. On first insert, they share the same Arc. But during
    // update inserts, Bucket.key gets replaced with a new Arc<K>, leaving both
    // the old and new keys in memory permanently."

    let cache: Cache<Arc<String>, String> = Cache::new(10);
    let key = Arc::new("shared_key".to_string());

    // First insert
    cache.insert(key.clone(), "value1".to_string());
    cache.run_pending_tasks();

    let count_after_first = Arc::strong_count(&key);

    assert_eq!(
        count_after_first, 2,
        "After first insert: expected 2 references (local + cache shared)"
    );

    // Update (second insert with same key)
    cache.insert(key.clone(), "value2".to_string());
    cache.run_pending_tasks();

    let count_after_update = Arc::strong_count(&key);

    assert_eq!(
        count_after_update, 3,
        "After update: Arc count is 3 (local + new Bucket.key + old key_hash.key)"
    );
}

#[cfg(feature = "future")]
#[tokio::test]
async fn test_key_stored_in_two_places_detailed_future() {
    let cache: FutureCache<Arc<String>, String> = FutureCache::new(10);
    let key = Arc::new("shared_key".to_string());

    // First insert
    cache.insert(key.clone(), "value1".to_string()).await;
    cache.run_pending_tasks().await;

    let count_after_first = Arc::strong_count(&key);

    assert_eq!(
        count_after_first, 2,
        "After first insert: expected 2 refs (local + shared in cache)"
    );

    // Update
    cache.insert(key.clone(), "value2".to_string()).await;
    cache.run_pending_tasks().await;

    let count_after_update = Arc::strong_count(&key);

    assert_eq!(
        count_after_update, 3,
        "After update: expected 3 refs (local + new Bucket.key + old key_hash.key)"
    );
}

#[cfg(feature = "sync")]
#[test]
fn test_key_memory_with_drop_counter() {
    // This test uses a drop counter to prove the old key is not freed immediately
    static DROP_COUNT: AtomicUsize = AtomicUsize::new(0);

    #[derive(Debug, Clone)]
    struct TrackedKey {
        id: usize,
        #[allow(dead_code)]
        data: Vec<u8>,
    }

    impl Drop for TrackedKey {
        fn drop(&mut self) {
            DROP_COUNT.fetch_add(1, Ordering::SeqCst);
        }
    }

    impl PartialEq for TrackedKey {
        fn eq(&self, other: &Self) -> bool {
            self.id == other.id
        }
    }

    impl Eq for TrackedKey {}

    impl std::hash::Hash for TrackedKey {
        fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
            self.id.hash(state);
        }
    }

    DROP_COUNT.store(0, Ordering::SeqCst);

    let cache: Cache<Arc<TrackedKey>, String> = Cache::new(10);
    let key = Arc::new(TrackedKey {
        id: 1,
        data: vec![0u8; 1024], // 1 KB
    });

    // First insert
    cache.insert(key.clone(), "value1".to_string());
    cache.run_pending_tasks();

    let count_after_first = Arc::strong_count(&key);
    let drops_after_first = DROP_COUNT.load(Ordering::SeqCst);

    assert_eq!(
        count_after_first, 2,
        "Expected 2 Arc refs after first insert"
    );
    assert_eq!(drops_after_first, 0, "No drops should occur yet");

    // Update - this replaces the value and demonstrates the Arc duplication
    cache.insert(key.clone(), "value2".to_string());
    cache.run_pending_tasks();

    let count_after_update = Arc::strong_count(&key);
    let drops_after_update = DROP_COUNT.load(Ordering::SeqCst);

    assert_eq!(count_after_update, 3, "Expected 3 Arc refs after update");
    assert_eq!(
        drops_after_update, 0,
        "Old Arc not dropped yet due to GC delay"
    );

    // Aggressive GC attempts
    for i in 0..200 {
        let temp_key = Arc::new(TrackedKey {
            id: i + 100,
            data: vec![0u8; 1024],
        });
        cache.insert(temp_key, format!("temp_{}", i));
    }
    cache.run_pending_tasks();

    let count_after_gc = Arc::strong_count(&key);

    // The Arc count remains 3, demonstrating the old key_hash.key is kept alive
    assert_eq!(
        count_after_gc, 3,
        "Even after GC attempts, Arc count remains 3"
    );
}
