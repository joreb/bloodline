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
| Benchmarks against `slotmap`, `generational-arena`, `thunderdome` | not started |
| Static effect handlers (`Handler`, `run_with`) | designed |
| Multiple dispatch behind a feature | designed |
| `0.1.0` on crates.io | not published |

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
