# Fix for Issue #473: Keys use double memory when using Arc<K>

## Problem

When using `Arc<K>` as cache keys, each update operation was creating a new `Arc` instance for the bucket key, keeping both the old and new instances alive due to crossbeam-epoch's delayed garbage collection. This resulted in unnecessary memory usage for keys.

### Root Cause

The cache internally wraps all keys in `Arc`, so when users provide `Arc<K>`, the internal structure uses `Arc<Arc<K>>`.

The key exists in two places within the cache structure:
1. `Bucket.key` - Type: `Arc<K>` (where K is the user's key type)
2. `ValueEntry.info.key_hash.key` - Type: `Arc<K>`

When K is already `Arc<T>` (user provides Arc-wrapped keys):
1. `Bucket.key` = `Arc<Arc<T>>`
2. `ValueEntry.info.key_hash.key` = `Arc<Arc<T>>`

During an update operation:
1. Find the old bucket
2. Create a **new** bucket with a **new** `Arc<Arc<T>>` instance (different Arc pointer)
3. The new bucket's ValueEntry reuses the EntryInfo (and thus KeyHash) from the old entry
4. Replace the old bucket with the new one
5. The old bucket (with its old Arc instance) gets queued for GC
6. Result: 3 Arc<T> references total:
   - 1 from user's variable
   - 1 from new bucket's key (new Arc<Arc<T>> pointing to the same Arc<T>)
   - 1 from old bucket's key (old Arc<Arc<T>> waiting for GC, pointing to the same Arc<T>)

After GC: drops to 2 references

## Solution

The fix operates at two levels:

###  1. CHT Layer (`src/cht/map/bucket.rs`)

Modified `insert_or_modify()` to reuse the key from the existing bucket when updating:
- Added `into_modify_bucket_with_old_key()` method that takes the old bucket's key
- Modified the update path to use this method instead of creating a new bucket with the state's key
- Added `K: Clone` trait bound (which is satisfied since Arc implements Clone)

This ensures that when creating a new bucket for an update, we clone the Arc from the old bucket rather than from the state. While `Arc::clone()` creates a new Arc pointer, it increments the reference count of the shared data.

### 2. Base Cache Layer (`src/sync/base_cache.rs` and `src/future/base_cache.rs`)

Modified the `on_modify` closure in `do_insert_with_hash()`:
- Extract the key from the old entry's KeyHash: `Arc::clone(&old_entry.entry_info().key_hash().key)`
- Use this key for the WriteOp instead of the one passed to insert()

This ensures we're using the SAME `Arc<K>` instance that's already in the EntryInfo, preventing the creation of duplicate Arc instances.

### Key Insight

When `K = Arc<T>`, both the bucket and the EntryInfo store `Arc<Arc<T>>`. By reusing the Arc from the old entry/bucket:
- The old bucket's Arc<Arc<T>> #1 points to Arc<T> #1
- The new bucket's Arc<Arc<T>> #2 also points to Arc<T> #1 (via Arc::clone)
- Only Arc<T> #1 exists (reference count = 2)
- When the old bucket is freed, Arc<Arc<T>> #1 is dropped, but Arc<T> #1 remains (count stays at 2)

Without the fix:
- Old bucket has Arc<Arc<T>> #1 → Arc<T> #1
- New bucket has Arc<Arc<T>> #2 → Arc<T> #2 (different!)  
- Both Arc<T> #1 and Arc<T> #2 point to the same T, but they're different Arc instances
- Result: 3 Arc references temporarily (until GC)

## Testing

Created comprehensive test suite in `tests/issue_473_key_double_memory.rs`:

- `test_key_arc_sharing_on_insert_and_update_sync/future`: Verifies Arc count stays at 2
- `test_key_stored_in_two_places_detailed/detailed_future`: Detailed breakdown with output
- `test_key_arc_cloning_behavior_future`: Tests with large 1MB key
- `test_demonstrates_arc_cloning_on_bucket_creation`: Demonstrates the fix with GC
- `test_key_memory_with_drop_counter`: Uses drop counter to verify no leaks

All tests now pass with Arc count = 2 throughout (no temporary spike to 3), proving the fix works.

## Performance Impact

- **Memory**: Eliminated temporary duplicate Arc instances when using `Arc<K>` keys
- **CPU**: Negligible - we still do Arc clones, just from the correct source
- **API**: No breaking changes - only added internal trait bounds on methods

## Files Modified

1. `src/cht/map/bucket.rs`:
   - Added `into_modify_bucket_with_old_key()` method
   - Modified `insert_or_modify()` to use old bucket's key
   - Added `K: Clone` trait bound

2. `src/cht/map/bucket_array_ref.rs`:
   - Added `where K: Clone` to `insert_with_or_modify_entry_and()`

3. `src/cht/segment.rs`:
   - Added `K: Clone` to `insert_entry_and()`
   - Added `K: Clone` to `insert_with_or_modify()`
   - Added `K: Clone` to `insert_with_or_modify_entry_and()`

4. `src/sync/base_cache.rs`:
   - Modified `on_modify` closure to use key from old entry

5. `src/future/base_cache.rs`:
   - Modified `on_modify` closure to use key from old entry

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
