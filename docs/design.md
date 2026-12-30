# Design

Why this crate exists, what it will and will not do, and how we will know it works.

## What Blood is, and why it is worth copying in part

Blood is a systems programming language from Anomaly, released in 2026. Its
pitch is memory safety without a garbage collector **and** without lifetime
annotations, plus algebraic effects, multiple dispatch, services in the
function signature, and content-addressed builds. The design notes live in
`anomalyco/blood` (`docs/features/ownership-spec.md`) and `jkindrix/blood`
(`docs/planning/DECISIONS.md`); both were read for this document. Claims about
Blood below are drawn from those sources, not from benchmarks we ran.

Two of Blood's choices are separable from the language:

1. **Generational memory safety.** A reference carries a generation counter.
   Free the region, bump the generation, and the stale reference is caught
   instead of reading freed memory. This is Vale's route rather than Rust's
   borrow checker.
2. **Effects in the signature.** Control flow the caller can see: no hidden
   async runtime, no invisible exceptions.

Rust already has the borrow checker, and that is the right default. But Rust
code that models graphs, plugin state, caches, or FFI edges routinely escapes
the borrow checker with `Rc<RefCell<_>>`, raw pointers, or bare indices. Each
of those gives up the property Blood makes explicit: a bad access is an error,
not undefined behaviour.

## Goal

Bring the *useful subset* of Blood's model to code that stays Rust:

- handles whose staleness is checked at access time,
- effect-style control flow that needs no nightly compiler for the static case,
- capability passing instead of ambient globals.

## Non-goals

- No rustc fork, no new syntax beyond attribute macros, no garbage collector.
- Not a rewrite of the Blood compiler in Rust.
- No claim that Rust is unsafe, or that this crate replaces the borrow checker.
- No `unsafe` in this crate. A generation check that can be bypassed is not
  worth shipping.

## Component 1: generational slots (shipped, `src/arena.rs`)

| Property | Decision | Why |
|---|---|---|
| Handle size | 8 bytes (`u32` index + `u32` generation) | Fits in a register, cheap to copy, comparable to `slotmap`'s 8-byte key |
| Stale access | returns `None` | The failure mode is a branch, not a crash |
| Double free | refused (`None`) | `remove` twice must not hand the same value out twice |
| Generation wrap | slot retires at `u32::MAX`, never reused | Wrapping would let an ancient handle alias a live slot |
| Allocation | free-list, O(1) insert and remove | Predictable, no rehash |
| Unsafety | none; `#![forbid(unsafe_code)]` | Enforced by the compiler, not by review |
| `no_std` | supported; `std` is a default feature you can switch off | Embedded and kernel-adjacent use is part of the point |

Comparison with the crates that already do this:

| Question | `slotmap` | `generational-arena` | `thunderdome` | `bloodline` |
|---|---|---|---|---|
| Stale key detected | ✓ | ✓ | — | ✓ |
| Key is 8 bytes | ✓ | ✓ | ✓ | ✓ |
| Generic key type per arena | ✓ | — | — | — |
| `no_std` | ✓ | — | ✓ | ✓ |
| Checked and unchecked modes | — | — | ✓ | planned |
| `unsafe` inside | ✓ | ✓ | ✓ | — |

`thunderdome` and `slotmap` are mature and faster in places. This crate's bet
is the invariant, not the speed: no `unsafe`, an honest `Option`, and a clear
stale generation rule. If a benchmark shows it is meaningfully slower on
insert-heavy loads, that goes in the README rather than in a drawer.

## Component 2: effect-style control flow (planned)

Stable Rust has no generators, so a general effect handler is not available
without a nightly feature or a CPS transform. The plan is therefore staged:

- **Static subset first.** A `Handler` trait with `run_with`, giving
  reader-style capabilities (`&Cap<Fs>`) and writer-style sinks
  (`&mut impl Sink<Log>`), with monomorphised dispatch. No runtime, no nightly.
- **Resumable subset second,** behind a `generators` feature, using
  `#[rustc_coroutine]`-adjacent stable-adjacent trickery only if it compiles on
  stable by then.
- **Comparison points:** the `eff` crate (nightly), `frunk` (HList-based
  effects), and plain trait objects. Documented in a table with a runnable
  example for each.

Non-negotiable: an example that shows the same program with and without the
effect layer, so a reader can judge whether the abstraction earns its keep.

## Component 3: multiple dispatch (planned, behind a feature)

An attribute macro that generates a `(TypeId, TypeId) -> fn` table with
startup registration, plus a static variant using trait bounds where the
types are known at compile time. Compared against `multidispatch` and manual
`match` dispatch. This is the least essential component and ships last.

## Milestones

| Milestone | Content | Acceptance |
|---|---|---|
| M0 | Arena, tests, docs, CI | `cargo test` green, `#![forbid(unsafe_code)]`, Miri clean |
| M1 | Benchmarks against `slotmap`, `generational-arena`, `thunderdome` | A table in the README with real numbers, bad ones included |
| M2 | Static effects subset and one runnable example pair | Example compiles on stable, handler swap tested |
| M3 | Multiple dispatch behind a feature | Macro tests, no nightly |
| M4 | `0.1.0` on crates.io | Owner approval before publishing |

## Risks

| Risk | Mitigation |
|---|---|
| The arena space is crowded | Differentiate on invariant and `no_std`, publish honest benchmarks, and be willing to say "use `slotmap`" |
| Effects on stable Rust is a research problem | Ship the static subset only; keep the resumable part behind a feature and out of the default build |
| Scope creep toward a language | The non-goals list is the contract; a PR that adds syntax gets closed |
| Stale-handle checks are cheap but not free | Measure the cost per access in M1, and offer an unchecked variant only with a type-level marker |
