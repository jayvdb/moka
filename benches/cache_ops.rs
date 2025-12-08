use criterion::{black_box, criterion_group, criterion_main, BenchmarkId, Criterion, Throughput};
use moka::sync::Cache;
use std::time::Duration;

fn insert_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("insert");

    for size in [100, 1000, 10000].iter() {
        group.throughput(Throughput::Elements(*size as u64));
        group.bench_with_input(BenchmarkId::from_parameter(size), size, |b, &size| {
            b.iter(|| {
                let cache: Cache<u64, String> = Cache::new(size);
                for i in 0..size {
                    cache.insert(black_box(i), black_box(format!("value-{}", i)));
                }
            });
        });
    }
    group.finish();
}

fn get_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("get");

    for size in [100, 1000, 10000].iter() {
        let cache: Cache<u64, String> = Cache::new(*size);
        for i in 0..*size {
            cache.insert(i, format!("value-{}", i));
        }

        group.throughput(Throughput::Elements(*size as u64));
        group.bench_with_input(BenchmarkId::from_parameter(size), size, |b, &size| {
            b.iter(|| {
                for i in 0..size {
                    let _ = cache.get(&black_box(i));
                }
            });
        });
    }
    group.finish();
}

fn mixed_operations_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("mixed_ops");

    for size in [100, 1000, 10000].iter() {
        group.throughput(Throughput::Elements(*size as u64));
        group.bench_with_input(BenchmarkId::from_parameter(size), size, |b, &size| {
            b.iter(|| {
                let cache: Cache<u64, String> = Cache::new(size);
                for i in 0..size {
                    // Mix of insert, get, and contains_key operations
                    if i % 3 == 0 {
                        cache.insert(black_box(i), black_box(format!("value-{}", i)));
                    } else if i % 3 == 1 {
                        let _ = cache.get(&black_box(i));
                    } else {
                        let _ = cache.contains_key(&black_box(i));
                    }
                }
            });
        });
    }
    group.finish();
}

fn eviction_benchmark(c: &mut Criterion) {
    let mut group = c.benchmark_group("eviction");

    // Create a small cache and insert more items than its capacity to trigger evictions
    let cache_size = 1000;
    let insert_count = 2000;

    group.throughput(Throughput::Elements(insert_count));
    group.bench_function("lru_eviction", |b| {
        b.iter(|| {
            let cache: Cache<u64, String> = Cache::new(cache_size);
            for i in 0..insert_count {
                cache.insert(black_box(i), black_box(format!("value-{}", i)));
            }
        });
    });

    group.finish();
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .measurement_time(Duration::from_secs(10))
        .sample_size(100);
    targets = insert_benchmark, get_benchmark, mixed_operations_benchmark, eviction_benchmark
}

criterion_main!(benches);
