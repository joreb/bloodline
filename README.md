# bloodline

**Blood-style memory safety for Rust, in a crate.** Stale handles become `None`
instead of undefined behaviour.

[Blood](https://github.com/anomalyco/blood) is Anomaly's 2026 systems language:
memory safety with no garbage collector and no lifetime annotations, because
every reference carries a generation counter. Rust keeps its borrow checker,
which is the better default. But Rust code that models graphs, plugin state,
caches, or FFI edges still reaches for `Rc<RefCell<_>>`, raw pointers, or bare
indices, and each of those turns a stale access into a bug you find later.

This crate is the narrow version of Blood's idea: an arena whose handles are
checked at access time.

```rust
use bloodline::Arena;

let mut arena = Arena::new();
let h = arena.insert("config");
assert_eq!(arena.get(h), Some(&"config"));

arena.remove(h);
assert_eq!(arena.get(h), None); // stale, and honestly reported
```

## Status

Early. The arena is implemented and tested; the effect layer and multiple
dispatch are designed, not written.

| Component | State |
|---|---|
| `Arena<T>` and `Handle` (8 bytes, generational) | implemented, tested |
| Benchmarks against `slotmap`, `generational-arena`, `thunderdome` | done, and this crate loses |
| Static effect handlers (`Handler`, `run_with`) | designed, not merged |
| Multiple dispatch behind a feature | designed |
| `0.1.0` on crates.io | not published |

## Benchmarks (M1, measured)

Run 30 Dec 2026 on 8 threads, `cargo bench --bench arena`. Values are
nanoseconds per element at one million elements, median of the reported
interval. Lower is better; the winner in each row is in bold.

| Operation | bloodline | slotmap | generational-arena | thunderdome |
|---|---|---|---|---|
| insert | 8.87 | **6.45** | 10.73 | 7.28 |
| get | 9.41 | 6.22 | 7.77 | **5.46** |
| remove | 18.78 | **14.03** | 19.88 | 16.63 |
| iterate | 5.83 | 4.39 | 4.70 | **2.88** |

At one thousand elements the same order holds except insert, where
`thunderdome` wins (14.5 ns against 36.5 for this crate): the fixed cost of the
free-list path shows up when the arena is small.

**This crate is between 1.3x and 2.5x slower than the best alternative.** If
you need raw arena speed, use `slotmap` or `thunderdome`. The product here is
the invariant, not the throughput.

What the generation check costs, measured against a local copy of the same
slot layout with the `u32` compare removed: about 2.6 ns per lookup at 100,000
elements (9.27 against 6.71). At one million the two arms overlap inside their
intervals, so no figure is quoted there.

At least part of the gap is likely layout, not the check: the slot stores
`Option<T>`, which for a `u64` payload is 16 bytes instead of 8, so an insert
touches roughly twice the memory it needs to. That is an inference from the
type, not a measurement, and the fix is a manual slot enum tracked in
[issue 5](https://github.com/joreb/bloodline/issues/5).

## Properties

- **No `unsafe`.** `#![forbid(unsafe_code)]`, so the invariant cannot be
  quietly weakened by a later commit.
- **No generation wrap.** A slot whose counter would overflow is retired
  instead of recycled, so a handle from long ago can never alias a live slot.
- **Double free refused.** `remove` on a stale handle returns `None`.
- **`no_std`.** `std` is a default feature; turn it off for embedded use.
- **8-byte handles.** One `u32` index, one `u32` generation.

## What it is not

Not a compiler, not a fork of rustc, not a replacement for the borrow checker,
and not a claim that Rust is unsafe. See [docs/design.md](docs/design.md) for
the reasoning, the comparison with existing arena crates, and the non-goals.

## Build

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## License

MIT. See [LICENSE](LICENSE).
