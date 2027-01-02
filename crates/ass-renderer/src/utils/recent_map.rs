//! A hash map that knows in which order its values were used, so that the one
//! used longest ago is found at once, however many there are.
//!
//! As in libass's cache (`ass_cache.c`), every value is in two lists: the one of
//! its hash, where it is looked for, and the one of all values by their last use.

use std::borrow::Borrow;
use std::hash::Hash;

use ahash::RandomState;

/// The place after the last one of a list.
const NONE: usize = usize::MAX;

/// The number of lists for the first values. It is always a power of two.
const FIRST_LISTS: usize = 16;

struct Slot<K, V> {
    /// `None` once the value is removed.
    entry: Option<(K, V)>,
    hash: u64,
    /// The next slot in the list of the hash, or the next free one.
    next: usize,
    /// The slots that were used last before this one and first after it.
    older: usize,
    newer: usize,
}

/// A hash map in the order in which its values were used.
pub(super) struct RecentMap<K, V> {
    slots: Vec<Slot<K, V>>,
    /// The first slot of every list of hashes.
    lists: Vec<usize>,
    hasher: RandomState,
    /// The first slot without a value.
    free: usize,
    oldest: usize,
    newest: usize,
    count: usize,
}

impl<K: Eq + Hash, V> RecentMap<K, V> {
    pub(super) fn new() -> Self {
        Self {
            slots: Vec::new(),
            lists: vec![NONE; FIRST_LISTS],
            hasher: RandomState::new(),
            free: NONE,
            oldest: NONE,
            newest: NONE,
            count: 0,
        }
    }

    /// The value for `key`, which is the one used last from now on.
    pub(super) fn use_mut<Q>(&mut self, key: &Q) -> Option<&mut V>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.use_slot(self.find(self.hasher.hash_one(key), key)?)
    }

    /// Keep `value` for `key` as the one used last. Returns the one before it.
    pub(super) fn insert(&mut self, key: K, value: V) -> Option<V> {
        let hash = self.hasher.hash_one(&key);
        if let Some(at) = self.find(hash, &key) {
            return self.use_slot(at).map(|kept| std::mem::replace(kept, value));
        }
        if self.count == self.lists.len() {
            self.double_lists();
        }
        let list = self.list(hash);
        let slot = Slot {
            entry: Some((key, value)),
            hash,
            next: self.lists[list],
            older: NONE,
            newer: NONE,
        };
        let at = if self.free == NONE {
            self.slots.push(slot);
            self.slots.len() - 1
        } else {
            let at = self.free;
            self.free = self.slots[at].next;
            self.slots[at] = slot;
            at
        };
        self.lists[list] = at;
        self.become_newest(at);
        self.count += 1;
        None
    }

    /// The value that was used longest ago.
    pub(super) fn oldest(&self) -> Option<&V> {
        let slot = self.slots.get(self.oldest)?;
        slot.entry.as_ref().map(|(_, value)| value)
    }

    /// Take out the value that was used longest ago.
    pub(super) fn remove_oldest(&mut self) -> Option<V> {
        let at = self.oldest;
        let slot = self.slots.get(at)?;
        let (list, next) = (self.list(slot.hash), slot.next);
        if self.lists[list] == at {
            self.lists[list] = next;
        } else {
            let mut before = self.lists[list];
            while self.slots[before].next != at {
                before = self.slots[before].next;
            }
            self.slots[before].next = next;
        }
        self.leave_order(at);
        self.slots[at].next = self.free;
        self.free = at;
        self.count -= 1;
        self.slots[at].entry.take().map(|(_, value)| value)
    }

    /// Whether there is a value for `key`. That doesn't count as a use.
    #[cfg(test)]
    pub(super) fn contains(&self, key: &K) -> bool {
        self.find(self.hasher.hash_one(key), key).is_some()
    }

    /// The number of the list for a `hash`.
    fn list(&self, hash: u64) -> usize {
        hash as usize & (self.lists.len() - 1)
    }

    /// The slot with the value for `key`, which has this `hash`.
    fn find<Q>(&self, hash: u64, key: &Q) -> Option<usize>
    where
        K: Borrow<Q>,
        Q: Eq + ?Sized,
    {
        let mut at = self.lists[self.list(hash)];
        while let Some(slot) = self.slots.get(at) {
            let is_same = |(kept, _): &(K, V)| kept.borrow() == key;
            if slot.hash == hash && slot.entry.as_ref().is_some_and(is_same) {
                return Some(at);
            }
            at = slot.next;
        }
        None
    }

    /// The value in a slot, which is the one used last from now on.
    fn use_slot(&mut self, at: usize) -> Option<&mut V> {
        self.leave_order(at);
        self.become_newest(at);
        self.slots[at].entry.as_mut().map(|(_, value)| value)
    }

    /// Spread the values over twice as many lists, so that these stay short.
    fn double_lists(&mut self) {
        self.lists = vec![NONE; self.lists.len() * 2];
        let mut at = self.oldest;
        while at != NONE {
            let list = self.list(self.slots[at].hash);
            self.slots[at].next = std::mem::replace(&mut self.lists[list], at);
            at = self.slots[at].newer;
        }
    }

    fn leave_order(&mut self, at: usize) {
        let (older, newer) = (self.slots[at].older, self.slots[at].newer);
        match self.slots.get_mut(older) {
            Some(slot) => slot.newer = newer,
            None => self.oldest = newer,
        }
        match self.slots.get_mut(newer) {
            Some(slot) => slot.older = older,
            None => self.newest = older,
        }
    }

    fn become_newest(&mut self, at: usize) {
        let older = std::mem::replace(&mut self.newest, at);
        self.slots[at].older = older;
        self.slots[at].newer = NONE;
        match self.slots.get_mut(older) {
            Some(slot) => slot.newer = at,
            None => self.oldest = at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{RecentMap, FIRST_LISTS};

    /// The steps of a simple generator of numbers that look random.
    fn next(state: &mut u32) -> usize {
        *state ^= *state << 13;
        *state ^= *state >> 17;
        *state ^= *state << 5;
        *state as usize
    }

    /// The same steps with a list that is searched from the start, the values
    /// used last at its end.
    #[test]
    fn values_are_found_and_removed_in_the_order_of_their_use() {
        let (mut map, mut list) = (RecentMap::new(), Vec::<(usize, usize)>::new());
        let mut state = 7;
        let mut most = 0;
        for step in 0..40_000 {
            let key = next(&mut state) % 300;
            let place = list.iter().position(|(other, _)| *other == key);
            let used = place.map(|place| list.remove(place));
            match next(&mut state) % 8 {
                0..=2 => {
                    let before = map.insert(key, step);
                    assert_eq!(before, used.map(|(_, value)| value));
                    list.push((key, step));
                }
                3..=5 => {
                    let value = map.use_mut(&key).copied();
                    assert_eq!(value, used.map(|(_, value)| value));
                    list.extend(used);
                }
                _ => {
                    if let Some((at, value)) = place.zip(used) {
                        list.insert(at, value);
                    }
                    let expected = (!list.is_empty()).then(|| list.remove(0).1);
                    assert_eq!(map.oldest().copied(), expected);
                    assert_eq!(map.remove_oldest(), expected);
                }
            }
            most = most.max(list.len());
            assert_eq!((map.count, map.slots.len()), (list.len(), most));
        }
        assert!(most > FIRST_LISTS * 4, "{most}");
    }

    #[test]
    fn an_emptied_map_can_be_filled_again() {
        let mut map = RecentMap::new();
        for _ in 0..2 {
            assert_eq!(map.oldest(), None);
            assert_eq!(map.remove_oldest(), None);
            for key in 0..3 {
                assert_eq!(map.insert(key.to_string(), key), None);
            }
            assert_eq!(map.use_mut("0"), Some(&mut 0));
            assert_eq!(map.use_mut("3"), None);
            let order = [(); 3].map(|()| map.remove_oldest());
            assert_eq!(order, [Some(1), Some(2), Some(0)]);
        }
        assert_eq!(map.slots.len(), 3);
    }
}
