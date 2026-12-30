//! Generational arena: handles that cannot outlive their slot silently.

use alloc::vec::Vec;
use core::fmt;

/// A handle into an [`Arena`].
///
/// Eight bytes: a 32-bit slot index and a 32-bit generation. The generation is
/// what makes a stale handle detectable, so the handle is deliberately opaque
/// and carries no lifetime parameter.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Handle {
    idx: u32,
    generation: u32,
}

impl Handle {
    /// The slot index. Useless on its own, useful for logging and debugging.
    #[inline]
    pub const fn index(self) -> u32 {
        self.idx
    }

    /// The generation this handle was issued in.
    #[inline]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl fmt::Debug for Handle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Handle({}v{})", self.idx, self.generation)
    }
}

/// Generation value at which a slot is retired instead of recycled.
///
/// Bumping past it would wrap and make an ancient handle look live again.
const RETIRED: u32 = u32::MAX;

struct Slot<T> {
    generation: u32,
    value: Option<T>,
    /// Index of the next free slot, when this slot is vacant.
    next_free: Option<u32>,
}

/// A generational arena.
///
/// Every [`insert`](Arena::insert) returns a [`Handle`] stamped with the
/// slot's current generation. [`remove`](Arena::remove) bumps that generation,
/// so any handle issued earlier fails its generation check and
/// [`get`](Arena::get) returns `None`.
///
/// # Example
///
/// ```
/// use bloodline::Arena;
///
/// let mut arena = Arena::new();
/// let a = arena.insert(1);
/// let b = arena.insert(2);
///
/// arena.remove(a);
/// let c = arena.insert(3); // reuses a's slot, with a new generation
///
/// assert_eq!(arena.get(a), None);
/// assert_eq!(arena.get(b), Some(&2));
/// assert_eq!(arena.get(c), Some(&3));
/// assert_eq!(arena.len(), 2);
/// ```
#[derive(Default)]
pub struct Arena<T> {
    slots: Vec<Slot<T>>,
    free_head: Option<u32>,
    len: usize,
}

impl<T> Arena<T> {
    /// A new, empty arena.
    #[inline]
    pub const fn new() -> Self {
        Self {
            slots: Vec::new(),
            free_head: None,
            len: 0,
        }
    }

    /// An empty arena with room for `capacity` values before reallocating.
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            slots: Vec::with_capacity(capacity),
            free_head: None,
            len: 0,
        }
    }

    /// Stores `value` and returns a handle to it.
    #[inline]
    pub fn insert(&mut self, value: T) -> Handle {
        // Take a free slot, skipping any that are retired. A retired slot must
        // never be handed out again, whatever state the free list is in.
        while let Some(idx) = self.free_head {
            let slot = &mut self.slots[idx as usize];
            self.free_head = slot.next_free;
            slot.next_free = None;
            if slot.generation == RETIRED {
                continue;
            }
            slot.value = Some(value);
            self.len += 1;
            return Handle {
                idx,
                generation: slot.generation,
            };
        }

        let idx = u32::try_from(self.slots.len()).expect("arena exceeds u32::MAX slots");
        self.slots.push(Slot {
            generation: 0,
            value: Some(value),
            next_free: None,
        });
        self.len += 1;
        Handle { idx, generation: 0 }
    }

    /// The value behind `handle`, or `None` if the handle is stale.
    #[inline]
    pub fn get(&self, handle: Handle) -> Option<&T> {
        let slot = self.slots.get(handle.idx as usize)?;
        if slot.generation == handle.generation {
            slot.value.as_ref()
        } else {
            None
        }
    }

    /// The value behind `handle`, mutably, or `None` if the handle is stale.
    #[inline]
    pub fn get_mut(&mut self, handle: Handle) -> Option<&mut T> {
        let slot = self.slots.get_mut(handle.idx as usize)?;
        if slot.generation == handle.generation {
            slot.value.as_mut()
        } else {
            None
        }
    }

    /// Takes the value out, leaving the handle stale.
    ///
    /// Returns `None` if the handle was already stale. The slot is recycled
    /// with a new generation, unless its generation counter is exhausted.
    #[inline]
    pub fn remove(&mut self, handle: Handle) -> Option<T> {
        let slot = self.slots.get_mut(handle.idx as usize)?;
        if slot.generation != handle.generation {
            return None;
        }
        let value = slot.value.take()?;
        self.len -= 1;
        self.retire_or_recycle(handle.idx);
        Some(value)
    }

    /// `true` if the handle still points at a live value.
    #[inline]
    pub fn contains(&self, handle: Handle) -> bool {
        self.get(handle).is_some()
    }

    /// Number of live values.
    #[inline]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// `true` when no value is live.
    #[inline]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Slots allocated so far, live or free.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// Drops every value. Existing handles all become stale.
    pub fn clear(&mut self) {
        for slot in &mut self.slots {
            slot.value = None;
            if slot.generation < RETIRED - 1 {
                slot.generation += 1;
            } else {
                slot.generation = RETIRED;
            }
        }
        self.free_head = None;
        for idx in (0..self.slots.len()).rev() {
            self.slots[idx].next_free = self.free_head;
            self.free_head = Some(idx as u32);
        }
        self.len = 0;
    }

    /// Iterates the live values.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.slots.iter().filter_map(|s| s.value.as_ref())
    }

    fn retire_or_recycle(&mut self, idx: u32) {
        let slot = &mut self.slots[idx as usize];
        if slot.generation >= RETIRED - 1 {
            // Exhausted: keep the slot out of circulation for good, so no
            // future handle can collide with a handle issued long ago.
            slot.generation = RETIRED;
            slot.next_free = None;
        } else {
            slot.generation += 1;
            slot.next_free = self.free_head;
            self.free_head = Some(idx);
        }
    }
}

impl<T> fmt::Debug for Arena<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Arena")
            .field("len", &self.len)
            .field("capacity", &self.slots.len())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn insert_then_get() {
        let mut arena = Arena::new();
        let h = arena.insert(7u8);
        assert_eq!(arena.get(h), Some(&7));
        assert_eq!(
            arena.get_mut(h).map(|v| {
                *v = 8;
                *v
            }),
            Some(8)
        );
        assert_eq!(arena.get(h), Some(&8));
    }

    #[test]
    fn removed_handle_is_stale() {
        let mut arena = Arena::new();
        let h = arena.insert("x");
        assert_eq!(arena.remove(h), Some("x"));
        assert_eq!(arena.get(h), None);
        assert_eq!(arena.remove(h), None, "double free is refused");
    }

    #[test]
    fn slot_reuse_does_not_revive_old_handle() {
        let mut arena = Arena::new();
        let old = arena.insert(1);
        arena.remove(old);
        let new = arena.insert(2);
        assert_eq!(old.index(), new.index(), "slot is reused");
        assert_ne!(old.generation(), new.generation());
        assert_eq!(arena.get(old), None);
        assert_eq!(arena.get(new), Some(&2));
    }

    #[test]
    fn clear_stales_everything() {
        let mut arena = Arena::new();
        let a = arena.insert(1);
        let b = arena.insert(2);
        arena.clear();
        assert!(arena.is_empty());
        assert_eq!(arena.get(a), None);
        assert_eq!(arena.get(b), None);
        let c = arena.insert(3);
        assert_eq!(arena.get(c), Some(&3));
    }

    #[test]
    fn exhausted_generation_retires_the_slot() {
        let mut arena = Arena::new();
        let h = arena.insert(1);
        arena.remove(h);
        // Force the worst case: a retired slot sitting on the free list.
        arena.slots[h.index() as usize].generation = RETIRED;
        arena.free_head = Some(h.index());
        arena.slots[h.index() as usize].next_free = None;

        let fresh = arena.insert(2);
        assert_ne!(fresh.index(), h.index(), "retired slot is not handed out");
        assert_eq!(arena.get(fresh), Some(&2));
    }

    #[test]
    fn iter_sees_only_live_values() {
        let mut arena = Arena::new();
        let a = arena.insert(1);
        let _b = arena.insert(2);
        let _c = arena.insert(3);
        arena.remove(a);
        let mut seen: Vec<_> = arena.iter().copied().collect();
        seen.sort_unstable();
        assert_eq!(seen, vec![2, 3]);
        assert_eq!(arena.len(), 2);
    }

    #[test]
    fn handle_is_eight_bytes() {
        assert_eq!(core::mem::size_of::<Handle>(), 8);
    }
}
