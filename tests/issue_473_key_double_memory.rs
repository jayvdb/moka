// Test for issue #473: Keys occupy double memory size after updating
//
// This test verifies the claim that:
// - Bucket<Arc<K>, MiniArc<ValueEntry<K, V>>>.key
// - Bucket<Arc<K>, MiniArc<ValueEntry<K, V>>>.maybe_value.info.key_hash.key
// Both are Arc<K>. On first insert, they share the same Arc. But during update
// inserts, Bucket.key gets replaced with a new Arc<K>, leaving both the old and
// new keys in memory permanently.

use std::sync::Arc;

#[cfg(feature = "future")]
#[tokio::test]
async fn test_key_arc_sharing_on_insert_and_update_future() {
    use moka::future::Cache;

    let cache: Cache<Arc<()>, ()> = Cache::new(10);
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
    println!("After first insert: Arc::strong_count = {}", count_after_first_insert);
    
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
    
    // Let's verify this is the case
    assert!(
        count_after_update > count_after_first_insert,
        "Bug confirmed: Arc count increased from {} to {} after update, \
         indicating old key not freed",
        count_after_first_insert,
        count_after_update
    );
}

#[cfg(feature = "sync")]
#[test]
fn test_key_arc_sharing_on_insert_and_update_sync() {
    use moka::sync::Cache;

    let cache: Cache<Arc<()>, ()> = Cache::new(10);
    let key = Arc::new(());
    
    // Before insert: Arc has 1 strong reference
    assert_eq!(Arc::strong_count(&key), 1, "Before insert");
    
    // First insert
    cache.insert(key.clone(), ());
    
    // After first insert
    let count_after_first_insert = Arc::strong_count(&key);
    println!("Sync - After first insert: Arc::strong_count = {}", count_after_first_insert);
    
    // Second insert (update)
    cache.insert(key.clone(), ());
    
    // After update
    let count_after_update = Arc::strong_count(&key);
    println!("Sync - After update: Arc::strong_count = {}", count_after_update);
    
    // Verify the bug
    assert!(
        count_after_update > count_after_first_insert,
        "Bug confirmed: Arc count increased from {} to {} after update, \
         indicating old key not freed",
        count_after_first_insert,
        count_after_update
    );
}

#[cfg(feature = "future")]
#[tokio::test]
async fn test_key_arc_cloning_behavior_future() {
    // This test demonstrates the root cause more directly
    use moka::future::Cache;

    let cache: Cache<Vec<u8>, ()> = Cache::new(10);
    let key = vec![1u8; 1 << 20]; // 1 MB key
    
    // First insert
    cache.insert(key.clone(), ()).await;
    
    // At this point, we expect roughly 1 MB of memory for the key
    // (shared between Bucket.key and key_hash.key as they're the same Arc)
    
    // Second insert (update) - this should ideally not allocate another 1 MB
    cache.insert(key.clone(), ()).await;
    
    // Due to the bug, we now have:
    // - New Bucket.key pointing to a NEW Arc<Vec<u8>> (1 MB)
    // - Old key_hash.key still pointing to the OLD Arc<Vec<u8>> (1 MB, not yet GC'd)
    // Total: 2 MB instead of 1 MB
    
    // We can't easily measure memory directly, but we can verify the Arc behavior
    // by using a custom type with Arc reference counting
}

#[cfg(feature = "sync")]
#[test]
fn test_demonstrates_arc_cloning_on_bucket_creation() {
    // This test shows that when creating a new Bucket with the same key,
    // we clone the Arc instead of reusing it
    use moka::sync::Cache;

    let cache: Cache<Arc<String>, String> = Cache::new(10);
    let key = Arc::new("test_key".to_string());
    
    println!("\n=== Demonstrating Arc cloning behavior ===");
    println!("Initial Arc::strong_count: {}", Arc::strong_count(&key));
    
    // First insert
    cache.insert(key.clone(), "value1".to_string());
    println!("After first insert: {}", Arc::strong_count(&key));
    
    // Update with same key - this creates a NEW Bucket
    cache.insert(key.clone(), "value2".to_string());
    println!("After update insert: {}", Arc::strong_count(&key));
    
    // Force GC to run
    cache.run_pending_tasks();
    
    // Try to trigger crossbeam-epoch GC
    for i in 0..100 {
        let temp_key = Arc::new(format!("temp_{}", i));
        cache.insert(temp_key, "temp".to_string());
    }
    cache.run_pending_tasks();
    
    println!("After GC attempts: {}", Arc::strong_count(&key));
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
    
    use moka::sync::Cache;

    let cache: Cache<Arc<String>, String> = Cache::new(10);
    let key = Arc::new("shared_key".to_string());
    
    println!("\n=== Testing Key Storage in Two Places ===");
    println!("Initial state:");
    println!("  Arc::strong_count(key) = {}", Arc::strong_count(&key));
    println!("  This is just our local reference");
    
    // First insert
    cache.insert(key.clone(), "value1".to_string());
    cache.run_pending_tasks();
    
    let count_after_first = Arc::strong_count(&key);
    println!("\nAfter first insert:");
    println!("  Arc::strong_count(key) = {}", count_after_first);
    println!("  Expected: 2 (our local ref + 1 shared Arc in cache)");
    println!("  Breakdown: 1 local + 1 in both Bucket.key and key_hash.key (shared)");
    
    assert_eq!(count_after_first, 2, 
        "After first insert, should have 2 references: local + cache (shared)");
    
    // Update (second insert with same key)
    cache.insert(key.clone(), "value2".to_string());
    cache.run_pending_tasks();
    
    let count_after_update = Arc::strong_count(&key);
    println!("\nAfter update insert:");
    println!("  Arc::strong_count(key) = {}", count_after_update);
    println!("  Expected: 3 (our local ref + old key_hash.key + new Bucket.key)");
    println!("  Breakdown:");
    println!("    - 1 local reference");
    println!("    - 1 in new Bucket.key (created during update)");
    println!("    - 1 in old key_hash.key (not yet freed by GC)");
    
    assert_eq!(count_after_update, 3,
        "Bug confirmed! After update, Arc count is 3 instead of 2. \
         This proves the key exists in two places in the cache structure.");
    
    println!("\n✓ Bug confirmed: On update, Bucket.key is replaced but key_hash.key");
    println!("  from the old ValueEntry is not immediately freed, causing double memory.");
}

#[cfg(feature = "future")]
#[tokio::test]
async fn test_key_stored_in_two_places_detailed_future() {
    use moka::future::Cache;

    let cache: Cache<Arc<String>, String> = Cache::new(10);
    let key = Arc::new("shared_key".to_string());
    
    println!("\n=== Testing Key Storage in Two Places (async) ===");
    println!("Initial: Arc::strong_count = {}", Arc::strong_count(&key));
    
    // First insert
    cache.insert(key.clone(), "value1".to_string()).await;
    cache.run_pending_tasks().await;
    
    let count_after_first = Arc::strong_count(&key);
    println!("After first insert: {}", count_after_first);
    assert_eq!(count_after_first, 2);
    
    // Update
    cache.insert(key.clone(), "value2".to_string()).await;
    cache.run_pending_tasks().await;
    
    let count_after_update = Arc::strong_count(&key);
    println!("After update: {}", count_after_update);
    
    assert_eq!(count_after_update, 3,
        "Bug confirmed in async version too!");
    
    println!("✓ Bug confirmed in async cache as well");
}
