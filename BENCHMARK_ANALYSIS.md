# Moka Cache Benchmark Analysis

**Date:** December 8, 2025  
**Benchmark:** cache_ops.rs  
**Report Location:** `target/criterion/report/index.html`

## Summary

Comprehensive benchmark tests were run on the Moka cache library covering four key operation categories: insert, get, mixed operations, and eviction scenarios.

## Results

### 1. Insert Performance

Tests pure insertion operations at different cache sizes:

| Cache Size | Time (µs) | Throughput (Melem/s) | Notes |
|------------|-----------|---------------------|-------|
| 100        | 53.16     | 1.88               | 16% outliers (low severe) |
| 1,000      | 470.43    | 2.13               | Good consistency |
| 10,000     | 5,988.9   | 1.67               | 22% outliers, slightly lower throughput |

**Analysis:**
- Insert throughput peaks at ~2.13 million elements/second for 1,000 items
- Performance is consistent across small to medium cache sizes
- Slight throughput decrease at 10,000 items likely due to increased eviction overhead
- Total time scales roughly linearly with cache size

### 2. Get Performance

Tests retrieval operations on pre-populated caches:

| Cache Size | Time (µs) | Throughput (Melem/s) | Notes |
|------------|-----------|---------------------|-------|
| 100        | 13.79     | 7.25               | Excellent performance |
| 1,000      | 141.83    | 7.05               | Very consistent |
| 10,000     | 1,763.9   | 5.67               | 20% slower than smaller sizes |

**Analysis:**
- **Get operations are 3-4x faster than inserts** (7.05 vs 2.13 Melem/s at 1K size)
- Excellent throughput consistency for small to medium caches (~7 Melem/s)
- Moderate slowdown at 10,000 items (5.67 Melem/s) due to cache lookup complexity
- Very low variance (few outliers), indicating predictable performance

### 3. Mixed Operations Performance

Tests realistic workloads with 33% insert, 33% get, 33% contains_key:

| Cache Size | Time (µs) | Throughput (Melem/s) | Notes |
|------------|-----------|---------------------|-------|
| 100        | 50.56     | 1.98               | Good performance |
| 1,000      | 238.80    | 4.19               | Best throughput |
| 10,000     | 2,089.2   | 4.79               | Excellent scaling |

**Analysis:**
- Mixed workload performs between pure insert and get operations (as expected)
- **Surprising result:** 10,000 items shows best throughput (4.79 Melem/s)
- This suggests good cache locality and efficient handling of mixed operations
- 23% outliers at 10K size indicate some variance in large cache operations

### 4. Eviction Performance

Tests LRU eviction when cache size (1,000) is exceeded by insertions (2,000):

| Test | Time (ms) | Throughput (Melem/s) | Notes |
|------|-----------|---------------------|-------|
| LRU Eviction | 1.166 | 1.72 | Consistent performance |

**Analysis:**
- Eviction adds minimal overhead (~20% slower than pure inserts)
- Very consistent performance with low variance
- Efficient LRU eviction implementation
- Throughput of 1.72 Melem/s is excellent for cache under pressure

## Key Findings

### Strengths
1. **Excellent Read Performance:** Get operations consistently achieve 5-7 Melem/s
2. **Scalability:** Performance scales well from 100 to 10,000 items
3. **Efficient Eviction:** LRU eviction adds minimal overhead
4. **Low Variance:** Most operations show consistent timing with few outliers

### Performance Characteristics
- **Read-optimized:** Get operations are 3-4x faster than writes
- **Linear scaling:** Time complexity appears linear with cache size
- **Robust under pressure:** Mixed operations and eviction scenarios perform well

### Potential Areas for Investigation
1. The slight throughput dip at 10,000 inserts (outliers suggest variance)
2. The interesting throughput improvement in mixed operations at large sizes
3. Cache warmup effects (visible in outlier patterns)

## Recommendations

1. **For read-heavy workloads:** Moka performs exceptionally well (7+ Melem/s)
2. **For write-heavy workloads:** Still good performance (~2 Melem/s for pure inserts)
3. **For production use:** Low variance indicates predictable performance characteristics
4. **Cache sizing:** Performance remains strong up to 10,000 items tested

## View Detailed Reports

HTML reports with graphs and detailed statistics are available at:
- Main report: `target/criterion/report/index.html`
- Individual benchmarks:
  - `target/criterion/insert/report/index.html`
  - `target/criterion/get/report/index.html`
  - `target/criterion/mixed_ops/report/index.html`
  - `target/criterion/eviction/lru_eviction/report/index.html`

Open these files in a web browser to see detailed visualizations, regression analysis, and historical comparisons.

## Running Benchmarks

To run these benchmarks again:
```bash
cargo bench --bench cache_ops --features sync
```

To run specific benchmark groups:
```bash
cargo bench --bench cache_ops --features sync insert
cargo bench --bench cache_ops --features sync get
```
