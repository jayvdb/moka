# Fix for Issue #473: Keys use double memory when using Arc<K>

## Problem

When using `Arc<K>` as cache keys, each update operation was creating a new `Arc` clone, keeping both the old and new `Arc` instances alive due to crossbeam-epoch's delayed garbage collection. This resulted in double memory usage for keys.

### Root Cause

The key was stored in two places within the cache structure:
1. `Bucket<K, V>.key` - The key in the hash table bucket
2. `ValueEntry<K, V>.info.key_hash.key` - The key in the value entry metadata

During an update operation (`insert` with an existing key), the code path was:
1. Find the old bucket with key
2. Create a **new** bucket with a **clone** of the Arc key
3. Replace the old bucket with the new one
4. The old bucket (with the old Arc) gets queued for garbage collection
5. Due to crossbeam-epoch's deferred reclamation, the old Arc stays alive
6. Result: 3 Arc references (1 local + 1 in new bucket + 1 in old bucket waiting for GC)

## Solution

Modified the `insert_or_modify` logic to **reuse** the Arc from the old bucket instead of cloning from the state:

### Code Changes

1. **`src/cht/map/bucket.rs`**: Added `into_modify_bucket_with_old_key()` method
   - Takes a reference to the old bucket's key
   - Reuses that key (via `.clone()` on the Arc, which is cheap) instead of the state's key
   - Avoids creating a new Arc instance

2. **`src/cht/map/bucket.rs`**: Modified `insert_or_modify()` to call the new method
   - Added `K: Clone` trait bound
   - Passes `&old_bucket.key` to reuse the existing Arc

3. **`src/cht/map/bucket_array_ref.rs`**: Added trait bounds
   - Added `where K: Clone` to `insert_with_or_modify_entry_and()`

4. **`src/cht/segment.rs`**: Added trait bounds
   - Added `K: Clone` to `insert_entry_and()`
   - Added `K: Clone` to `insert_with_or_modify()`
   - Added `K: Clone` to `insert_with_or_modify_entry_and()`

### Key Insight

When `K = Arc<T>`, calling `.clone()` on an Arc is just an atomic increment - it creates a new Arc pointing to the **same** data. The fix ensures we clone the Arc that's already in the bucket, which means both the old and new bucket references point to the same Arc instance. When the old bucket is eventually freed by GC, it releases its reference to the **same** Arc, so the Arc count returns to the expected value.

## Testing

Created comprehensive test suite in `tests/issue_473_key_double_memory.rs`:

- `test_key_arc_sharing_on_insert_and_update_sync/future`: Verifies Arc count stays at 2
- `test_key_stored_in_two_places_detailed`: Detailed breakdown with output
- `test_key_arc_cloning_behavior_future`: Async version
- `test_demonstrates_arc_cloning_on_bucket_creation`: Demonstrates the fix with GC
- `test_key_memory_with_drop_counter`: Uses drop counter to verify no leaks

All tests now pass with Arc count = 2 (instead of 3), proving the fix works.

## Performance Impact

- **Memory**: Reduced memory usage when using `Arc<K>` keys - no longer keeps duplicate Arc instances
- **CPU**: Negligible - we still do one Arc clone, just from a different source
- **API**: No breaking changes - only added internal trait bounds on methods that already required clonable keys in practice

## Verification

```bash
# Run the issue-specific tests
cargo test --features sync --test issue_473_key_double_memory
cargo test --features future --test issue_473_key_double_memory

# Run full test suite
cargo test --features sync
cargo test --features future
```

All tests pass successfully.
