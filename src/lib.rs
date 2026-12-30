//! # bloodline
//!
//! Blood-style memory safety for Rust, in a crate.
//!
//! The [Blood] language (Anomaly, 2026) gets memory safety without a garbage
//! collector and without lifetime annotations: every reference carries a
//! generation counter, and a reference into freed memory is a checked error
//! rather than undefined behaviour.
//!
//! Rust's borrow checker is excellent and stays the default. But there is a
//! real class of code where lifetimes get in the way: graphs, plugin state,
//! caches, FFI edges, game worlds, long-lived registries. Today that code
//! reaches for `Rc<RefCell<_>>`, raw pointers, or an index into a `Vec`.
//!
//! `bloodline` is the narrow version of Blood's idea: an arena whose handles
//! are checked at access time, so the failure mode is `None`, not a crash in
//! production three weeks later.
//!
//! ```
//! use bloodline::Arena;
//!
//! let mut arena = Arena::new();
//! let h = arena.insert("config");
//! assert_eq!(arena.get(h), Some(&"config"));
//! arena.remove(h);
//! assert_eq!(arena.get(h), None); // stale, and honestly reported
//! ```
//!
//! ## What this crate is not
//!
//! It is not a reimplementation of the Blood compiler, and it does not weaken
//! the borrow checker. It is one data structure with a strong invariant.
//!
//! [Blood]: https://github.com/anomalyco/blood

#![cfg_attr(all(not(feature = "std"), not(test)), no_std)]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod arena;
#[cfg(feature = "std")]
pub mod effects;

pub use arena::{Arena, Handle};
