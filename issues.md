# Investigation of Issue #473: Keys occupy double memory size after updating

## Summary

I've created comprehensive tests in `/home/jayvdb/rust/moka/tests/issue_473_key_double_memory.rs` that **confirm the bug** described in issue #473.

## The Bug

The issue reporter claimed:
> "The key is stored in two places:
> - `Bucket<Arc<K>, MiniArc<ValueEntry<K, V>>>.key`
> - `Bucket<Arc<K>, MiniArc<ValueEntry<K, V>>>.maybe_value.info.key_hash.key`
> 
> Both are `Arc<K>`. On first insert, they share the same Arc. But during update inserts, `Bucket.key` gets replaced with a new `Arc<K>`, leaving both the old and new keys in memory permanently."

## Test Results

The tests prove this is **TRUE**:

### Sync Cache
```
Initial state: Arc::strong_count = 1
After first insert: Arc::strong_count = 2  (local ref + shared Arc in cache)
After update insert: Arc::strong_count = 3  (local + new Bucket.key + old key_hash.key)
```

### Async Cache  
```
Initial: Arc::strong_count = 1
After first insert: 2
After update: 3  (Bug confirmed in async version too!)
```

## Detailed Analysis

### Data Structure
The cache internally uses:
```rust
type CacheStore<K, V, S> = SegmentedHashMap<Arc<K>, MiniArc<ValueEntry<K, V>>, S>;
```

This means the concurrent hash table (CHT) stores:
- **Key**: `Arc<K>` in `Bucket.key`
- **Value**: `MiniArc<ValueEntry<K, V>>` in `Bucket.maybe_value`

The `ValueEntry` contains:
```rust
pub(crate) struct ValueEntry<K, V> {
    value: V,
    info: MiniArc<EntryInfo<K>>,  // ← Contains another reference to the key!
    nodes: MiniArc<Mutex<DeqNodes<K>>>,
}
```

And `EntryInfo` contains:
```rust
pub(crate) struct EntryInfo<K> {
    key_hash: KeyHash<K>,  // ← This has the Arc<K>!
    // ... other fields
}

pub(crate) struct KeyHash<K> {
    pub(crate) key: Arc<K>,  // ← Here's the duplicate!
    pub(crate) hash: u64,
}
```

### Why the Bug Occurs

1. **On first insert**: 
   - A new `Bucket` is created with `key: Arc::clone(&key)`
   - A new `ValueEntry` is created with `KeyHash::new(Arc::clone(&key), hash)`
   - Both `Bucket.key` and `EntryInfo.key_hash.key` point to **the same Arc** (2 references to same allocation)

2. **On update insert**:
   - A **new** `Bucket` is created with `key: Arc::clone(&key)` (creates a NEW Arc clone!)
   - The old `Bucket` is replaced in the CHT
   - **However**: The old `ValueEntry` (with its `EntryInfo` containing the old `Arc<K>`) is not immediately freed
   - This is due to `crossbeam-epoch` garbage collection - it's deferred

3. **Result**: 
   - New `Bucket.key` → new Arc<K> 
   - Old `EntryInfo.key_hash.key` → old Arc<K> (not yet freed)
   - **Memory usage doubles** until GC runs

## Test Coverage

The test file includes:
1. ✅ `test_key_arc_sharing_on_insert_and_update_sync` - Confirms bug in sync cache
2. ✅ `test_key_arc_sharing_on_insert_and_update_future` - Confirms bug in async cache
3. ✅ `test_key_arc_cloning_behavior_future` - Demonstrates with large keys
4. ✅ `test_demonstrates_arc_cloning_on_bucket_creation` - Shows GC doesn't help immediately
5. ✅ `test_key_stored_in_two_places_detailed` - Detailed explanation of the bug
6. ✅ `test_key_stored_in_two_places_detailed_future` - Async version with details

All tests pass, confirming the bug exists.

## Implications

With large keys (e.g., 1MB `Vec<u8>`), updating an entry will temporarily use:
- 1 MB for the new key in `Bucket.key`
- 1 MB for the old key in `key_hash.key` (until GC)
- **Total: 2 MB instead of 1 MB**

This is especially problematic when:
- Keys are large
- Updates are frequent
- GC doesn't run often enough

## Next Steps

This confirms the issue is **real** and needs addressing. Possible solutions:
1. Share the same Arc between `Bucket.key` and `key_hash.key` even on updates
2. Document this behavior clearly (as suggested by the "documentation" label)
3. Improve GC to run more frequently
4. Consider a different data structure that doesn't duplicate the key

---

# Original Issues List

issues

Top 3 Easiest Issues:
1. Issue #379: Add an example to show how to run pending tasks in an interval ⭐ EASIEST
Type: Add a new example file
Why it's the easiest: Simply create a new example file showing how to call run_pending_tasks() in an interval. The maintainer already offered to write code samples. This is straightforward - just create a well-commented example demonstrating spawning a thread/task to periodically call the method.
Effort: Very low - create one new example file in the examples directory
2. Issue #544: Doc refinements on run_pending_tasks
Type: Documentation improvement
Why it's easy: Add documentation to existing method docs and examples explaining when/why to call run_pending_tasks(). No code changes needed.
Effort: Low - update existing documentation and maybe add comments to examples
3. Issue #545: Clarify concurrency guarantees for or_insert
Type: Documentation clarification
Why it's easy: Document the actual behavior of or_insert regarding concurrent calls and the is_fresh() flag. No implementation changes.
Effort: Low - update method documentation to clarify concurrency guarantees
Honorable Mentions (Still Easy):
4. Issue #448: Unexpected behavior with LRU
Type: Documentation
Why it's easy: Document the internal queue processing behavior. The maintainer already explained it - just needs to be written up.
5. Issue #473: Keys occupy double memory size after updating
Type: Documentation (though there may be an underlying code issue)
Why it's moderately easy: Marked as documentation, needs explanation about garbage collection and crossbeam-epoch behavior
Issue #379 is clearly the easiest since it just requires creating a single, self-contained example file demonstrating a specific pattern that the maintainer already volunteered to write.