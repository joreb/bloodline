//! Criterion benchmarks: `bloodline` against `slotmap`, `generational-arena`
//! and `thunderdome`.
//!
//! Every crate stores the same `u64` values, is built with `with_capacity` when
//! the crate offers it, and is measured at 100% occupancy (no holes) so the
//! four are doing the same work. Numbers are per element, from
//! `cargo bench --bench arena`.
//!
//! The `gen_check` group isolates the generation comparison itself: the
//! `unchecked` arm is a local copy of `bloodline`'s slot layout whose `get`
//! does the same bounds check and `Option` unwrap but skips the `u32`
//! generation compare. The difference is the cost of the check, on this
//! machine, for a 100% hit rate. It is not a public unchecked API.

use std::hint::black_box;
use std::time::Duration;

use criterion::{criterion_group, criterion_main, BatchSize, Criterion, Throughput};

const SIZES: [usize; 3] = [1_000, 100_000, 1_000_000];

/// Slot layout identical to `bloodline`'s, minus the generation comparison in
/// `get`. Used only to price the check.
#[allow(dead_code)]
mod unchecked {
    pub struct Slot<T> {
        pub generation: u32,
        pub value: Option<T>,
        pub next_free: Option<u32>,
    }

    /// The index half of a handle, so the unchecked arm reads the same 8 bytes.
    #[derive(Clone, Copy)]
    pub struct Handle(pub u32);

    pub struct Arena<T> {
        pub slots: Vec<Slot<T>>,
    }

    impl<T> Arena<T> {
        pub fn with_values(values: Vec<T>) -> Self {
            Self {
                slots: values
                    .into_iter()
                    .map(|value| Slot {
                        generation: 0,
                        value: Some(value),
                        next_free: None,
                    })
                    .collect(),
            }
        }

        #[inline]
        pub fn get(&self, idx: u32) -> Option<&T> {
            self.slots.get(idx as usize)?.value.as_ref()
        }
    }
}

fn bench_insert(c: &mut Criterion) {
    let mut group = c.benchmark_group("insert");
    for n in SIZES {
        group.throughput(Throughput::Elements(n as u64));

        group.bench_function(format!("bloodline/{n}"), |b| {
            b.iter_batched(
                || bloodline::Arena::<u64>::with_capacity(n),
                |mut arena| {
                    for i in 0..n {
                        black_box(arena.insert(black_box(i as u64)));
                    }
                    arena
                },
                BatchSize::SmallInput,
            );
        });

        group.bench_function(format!("slotmap/{n}"), |b| {
            b.iter_batched(
                || slotmap::SlotMap::<slotmap::DefaultKey, u64>::with_capacity(n),
                |mut arena| {
                    for i in 0..n {
                        black_box(arena.insert(black_box(i as u64)));
                    }
                    arena
                },
                BatchSize::SmallInput,
            );
        });

        group.bench_function(format!("generational-arena/{n}"), |b| {
            b.iter_batched(
                || generational_arena::Arena::<u64>::with_capacity(n),
                |mut arena| {
                    for i in 0..n {
                        black_box(arena.insert(black_box(i as u64)));
                    }
                    arena
                },
                BatchSize::SmallInput,
            );
        });

        group.bench_function(format!("thunderdome/{n}"), |b| {
            b.iter_batched(
                || thunderdome::Arena::<u64>::with_capacity(n),
                |mut arena| {
                    for i in 0..n {
                        black_box(arena.insert(black_box(i as u64)));
                    }
                    arena
                },
                BatchSize::SmallInput,
            );
        });
    }
    group.finish();
}

fn bench_get(c: &mut Criterion) {
    let mut group = c.benchmark_group("get");
    for n in SIZES {
        group.throughput(Throughput::Elements(n as u64));

        let mut arena = bloodline::Arena::with_capacity(n);
        let handles: Vec<_> = (0..n).map(|i| arena.insert(i as u64)).collect();
        group.bench_function(format!("bloodline/{n}"), |b| {
            b.iter(|| {
                let mut sum = 0u64;
                for h in &handles {
                    sum = sum.wrapping_add(*arena.get(black_box(*h)).unwrap());
                }
                black_box(sum)
            });
        });

        let mut arena = slotmap::SlotMap::with_capacity(n);
        let keys: Vec<_> = (0..n).map(|i| arena.insert(i as u64)).collect();
        group.bench_function(format!("slotmap/{n}"), |b| {
            b.iter(|| {
                let mut sum = 0u64;
                for k in &keys {
                    sum = sum.wrapping_add(*arena.get(black_box(*k)).unwrap());
                }
                black_box(sum)
            });
        });

        let mut arena = generational_arena::Arena::with_capacity(n);
        let keys: Vec<_> = (0..n).map(|i| arena.insert(i as u64)).collect();
        group.bench_function(format!("generational-arena/{n}"), |b| {
            b.iter(|| {
                let mut sum = 0u64;
                for k in &keys {
                    sum = sum.wrapping_add(*arena.get(black_box(*k)).unwrap());
                }
                black_box(sum)
            });
        });

        let mut arena = thunderdome::Arena::with_capacity(n);
        let keys: Vec<_> = (0..n).map(|i| arena.insert(i as u64)).collect();
        group.bench_function(format!("thunderdome/{n}"), |b| {
            b.iter(|| {
                let mut sum = 0u64;
                for k in &keys {
                    sum = sum.wrapping_add(*arena.get(black_box(*k)).unwrap());
                }
                black_box(sum)
            });
        });
    }
    group.finish();
}

fn bench_remove(c: &mut Criterion) {
    let mut group = c.benchmark_group("remove");
    for n in SIZES {
        group.throughput(Throughput::Elements(n as u64));

        group.bench_function(format!("bloodline/{n}"), |b| {
            b.iter_batched(
                || {
                    let mut arena = bloodline::Arena::with_capacity(n);
                    let handles: Vec<_> = (0..n).map(|i| arena.insert(i as u64)).collect();
                    (arena, handles)
                },
                |(mut arena, handles)| {
                    for h in handles {
                        black_box(arena.remove(black_box(h)));
                    }
                    arena
                },
                BatchSize::SmallInput,
            );
        });

        group.bench_function(format!("slotmap/{n}"), |b| {
            b.iter_batched(
                || {
                    let mut arena = slotmap::SlotMap::with_capacity(n);
                    let keys: Vec<_> = (0..n).map(|i| arena.insert(i as u64)).collect();
                    (arena, keys)
                },
                |(mut arena, keys)| {
                    for k in keys {
                        black_box(arena.remove(black_box(k)));
                    }
                    arena
                },
                BatchSize::SmallInput,
            );
        });

        group.bench_function(format!("generational-arena/{n}"), |b| {
            b.iter_batched(
                || {
                    let mut arena = generational_arena::Arena::with_capacity(n);
                    let keys: Vec<_> = (0..n).map(|i| arena.insert(i as u64)).collect();
                    (arena, keys)
                },
                |(mut arena, keys)| {
                    for k in keys {
                        black_box(arena.remove(black_box(k)));
                    }
                    arena
                },
                BatchSize::SmallInput,
            );
        });

        group.bench_function(format!("thunderdome/{n}"), |b| {
            b.iter_batched(
                || {
                    let mut arena = thunderdome::Arena::with_capacity(n);
                    let keys: Vec<_> = (0..n).map(|i| arena.insert(i as u64)).collect();
                    (arena, keys)
                },
                |(mut arena, keys)| {
                    for k in keys {
                        black_box(arena.remove(black_box(k)));
                    }
                    arena
                },
                BatchSize::SmallInput,
            );
        });
    }
    group.finish();
}

fn bench_iterate(c: &mut Criterion) {
    let mut group = c.benchmark_group("iterate");
    for n in SIZES {
        group.throughput(Throughput::Elements(n as u64));

        let mut arena = bloodline::Arena::with_capacity(n);
        for i in 0..n {
            arena.insert(i as u64);
        }
        group.bench_function(format!("bloodline/{n}"), |b| {
            b.iter(|| black_box(arena.iter().copied().fold(0u64, u64::wrapping_add)));
        });

        let mut arena = slotmap::SlotMap::with_capacity(n);
        for i in 0..n {
            arena.insert(i as u64);
        }
        group.bench_function(format!("slotmap/{n}"), |b| {
            b.iter(|| black_box(arena.iter().map(|(_, v)| *v).fold(0u64, u64::wrapping_add)));
        });

        let mut arena = generational_arena::Arena::with_capacity(n);
        for i in 0..n {
            arena.insert(i as u64);
        }
        group.bench_function(format!("generational-arena/{n}"), |b| {
            b.iter(|| black_box(arena.iter().map(|(_, v)| *v).fold(0u64, u64::wrapping_add)));
        });

        let mut arena = thunderdome::Arena::with_capacity(n);
        for i in 0..n {
            arena.insert(i as u64);
        }
        group.bench_function(format!("thunderdome/{n}"), |b| {
            b.iter(|| black_box(arena.iter().map(|(_, v)| *v).fold(0u64, u64::wrapping_add)));
        });
    }
    group.finish();
}

/// What the generation comparison costs per hit, same layout otherwise.
fn bench_gen_check(c: &mut Criterion) {
    let mut group = c.benchmark_group("gen_check");
    for n in SIZES {
        group.throughput(Throughput::Elements(n as u64));

        let mut checked = bloodline::Arena::with_capacity(n);
        let checked_handles: Vec<_> = (0..n).map(|i| checked.insert(i as u64)).collect();

        let values: Vec<u64> = (0..n).map(|i| i as u64).collect();
        let unchecked = unchecked::Arena::with_values(values);
        // Same 8-byte handles as the checked arm, so only the comparison differs.
        let unchecked_handles: Vec<unchecked::Handle> =
            (0..n).map(|i| unchecked::Handle(i as u32)).collect();

        group.bench_function(format!("checked/{n}"), |b| {
            b.iter(|| {
                let mut sum = 0u64;
                for h in &checked_handles {
                    sum = sum.wrapping_add(*checked.get(black_box(*h)).unwrap());
                }
                black_box(sum)
            });
        });

        group.bench_function(format!("unchecked/{n}"), |b| {
            b.iter(|| {
                let mut sum = 0u64;
                for h in &unchecked_handles {
                    sum = sum.wrapping_add(*unchecked.get(black_box(h.0)).unwrap());
                }
                black_box(sum)
            });
        });
    }
    group.finish();
}

fn configure(c: &mut Criterion) {
    bench_insert(c);
    bench_get(c);
    bench_remove(c);
    bench_iterate(c);
    bench_gen_check(c);
}

// Keep criterion's warm-up short on a laptop; the sample count still gives a
// usable confidence interval at 1e6 where one iteration is milliseconds.
criterion_group! {
    name = benches;
    config = Criterion::default()
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(3))
        .sample_size(30);
    targets = configure
}
criterion_main!(benches);
