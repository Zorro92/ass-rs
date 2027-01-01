//! Values kept between frames, within a limit on the memory they take.
//!
//! What was used longest ago is dropped first, as in libass, and some more than
//! has to be, so that not every new value drops another one.
//!
//! That only happens when the owner of a cache trims it. Those of masks are
//! trimmed between frames. A frame that needs more than the limit would
//! otherwise lose the masks that it is yet to draw, which are the ones that the
//! last frame drew, and make all of them again every time.

use std::borrow::Borrow;
use std::hash::Hash;
use std::sync::Arc;

use ahash::AHashMap;

struct Entry<V> {
    value: Arc<V>,
    /// The bytes that the value takes.
    size: usize,
    /// The time on the clock of the cache when it was used last.
    used: u64,
}

/// The values used last, each found by its key. Whoever adds some has to
/// [`trim`](Self::trim) it now and then.
pub(crate) struct LimitedCache<K, V> {
    entries: AHashMap<K, Entry<V>>,
    /// The bytes that the values take.
    bytes: usize,
    /// The bytes that they may take once the cache is trimmed.
    max_bytes: usize,
    /// How often any of them was used.
    clock: u64,
    /// The time when the cache was trimmed last.
    last_trim: u64,
    /// The time of the last call of [`drop_oldest`](Self::drop_oldest).
    last_drop: u64,
}

impl<K: Eq + Hash, V> LimitedCache<K, V> {
    /// An empty cache for values of `max_bytes` together.
    pub(crate) fn new(max_bytes: usize) -> Self {
        Self {
            entries: AHashMap::new(),
            bytes: 0,
            max_bytes,
            clock: 0,
            last_trim: 0,
            last_drop: 0,
        }
    }

    /// The bytes that the values take.
    pub(crate) const fn kept_bytes(&self) -> usize {
        self.bytes
    }

    /// Drop the values used longest ago if all of them take more than the limit,
    /// but none that was used since the last time.
    pub(crate) fn trim(&mut self) {
        if self.bytes > self.max_bytes {
            self.drop_beyond(after_trimming(self.max_bytes), self.last_trim);
        }
        self.last_trim = self.clock;
    }

    /// Drop the values used longest ago, so that the others take this `share` of
    /// the memory, but none that was used since the last time.
    pub(crate) fn drop_oldest(&mut self, share: f64) {
        self.drop_beyond((self.bytes as f64 * share) as usize, self.last_drop);
        self.last_drop = self.clock;
    }

    /// Drop the values used longest ago until the others take no more than
    /// `max_bytes`, but none that was used after the time `last`.
    fn drop_beyond(&mut self, max_bytes: usize, last: u64) {
        let entries = self.entries.values();
        let mut uses: Vec<_> = entries.map(|entry| (entry.used, entry.size)).collect();
        uses.retain(|(used, _)| *used <= last);
        uses.sort_unstable();
        let mut last_dropped = 0;
        for (used, size) in uses {
            if self.bytes <= max_bytes {
                break;
            }
            self.bytes -= size;
            last_dropped = used;
        }
        self.entries.retain(|_, entry| entry.used > last_dropped);
    }

    /// Drop all values.
    pub(crate) fn clear(&mut self) {
        *self = Self::new(self.max_bytes);
    }

    /// The value for `key`, if it is still kept.
    pub(crate) fn get<Q>(&mut self, key: &Q) -> Option<Arc<V>>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        self.get_growing(key, |_| 0)
    }

    /// The value for `key`, if it is still kept. It takes as many bytes from now
    /// on as `size` tells, unless it took more before.
    pub(crate) fn get_growing<Q>(
        &mut self,
        key: &Q,
        size: impl FnOnce(&V) -> usize,
    ) -> Option<Arc<V>>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        let entry = self.entries.get_mut(key)?;
        self.clock += 1;
        entry.used = self.clock;
        let growth = size(&entry.value).saturating_sub(entry.size);
        entry.size += growth;
        self.bytes += growth;
        Some(Arc::clone(&entry.value))
    }

    /// Keep `value`, of `size` bytes, for `key`.
    pub(crate) fn store(&mut self, key: K, value: Arc<V>, size: usize) {
        self.clock += 1;
        self.bytes += size;
        let used = self.clock;
        let replaced = self.entries.insert(key, Entry { value, size, used });
        self.bytes -= replaced.map_or(0, |entry| entry.size);
    }
}

/// The bytes that are left of values that take more than `max_bytes`.
pub(crate) const fn after_trimming(max_bytes: usize) -> usize {
    max_bytes - max_bytes / 8
}

#[cfg(test)]
mod tests {
    use super::{Arc, LimitedCache};

    /// The keys from 0 to 9 that `cache` still has a value for.
    fn kept(cache: &LimitedCache<u8, u8>) -> Vec<u8> {
        (0..10)
            .filter(|key| cache.entries.contains_key(key))
            .collect()
    }

    /// A cache for `max_bytes` with values of `size` for the keys from 0 to
    /// `count`, used in this order.
    fn filled(max_bytes: usize, count: u8, size: usize) -> LimitedCache<u8, u8> {
        let mut cache = LimitedCache::new(max_bytes);
        for key in 0..count {
            cache.store(key, Arc::new(key), size);
        }
        cache
    }

    #[test]
    fn values_stay_until_they_take_more_than_the_limit() {
        let mut cache = filled(20, 5, 4);
        for _ in 0..3 {
            cache.trim();
            assert_eq!((kept(&cache).len(), cache.kept_bytes()), (5, 20));
        }
        assert!(cache.get(&5).is_none());
    }

    #[test]
    fn the_values_used_longest_ago_are_dropped_first() {
        let mut cache = filled(32, 8, 4);
        cache.trim();
        assert!(cache.get(&0).is_some());
        cache.store(8, Arc::new(8), 5);
        cache.trim();
        assert_eq!(kept(&cache), [0, 4, 5, 6, 7, 8]);
        assert_eq!(cache.kept_bytes(), 25);
    }

    /// All of them are drawn again in the next frame.
    #[test]
    fn a_frame_beyond_the_limit_keeps_what_it_uses() {
        let mut cache = filled(20, 8, 6);
        for _ in 0..3 {
            cache.trim();
            assert!((0..8).all(|key| cache.get(&key).is_some()));
            cache.drop_oldest(0.1);
            assert_eq!(cache.kept_bytes(), 48);
        }
        cache.trim();
        assert!(cache.get(&2).is_some());
        cache.trim();
        assert_eq!(kept(&cache), [2, 6, 7]);
    }

    #[test]
    fn values_that_were_used_are_not_dropped() {
        let mut cache = filled(100, 3, 4);
        cache.drop_oldest(0.0);
        assert!(cache.get(&1).is_some());
        assert_eq!(cache.kept_bytes(), 12);
        cache.drop_oldest(0.0);
        assert_eq!((kept(&cache), cache.kept_bytes()), (vec![1], 4));
        cache.drop_oldest(0.0);
        assert_eq!((kept(&cache), cache.kept_bytes()), (vec![], 0));
    }

    #[test]
    fn a_share_of_the_values_is_kept() {
        let mut cache = filled(100, 8, 2);
        cache.drop_oldest(0.0);
        cache.drop_oldest(0.5);
        assert_eq!((kept(&cache), cache.kept_bytes()), (vec![4, 5, 6, 7], 8));
        assert!(cache.get(&4).is_some() && cache.get(&6).is_some());
        cache.drop_oldest(0.25);
        assert_eq!((kept(&cache), cache.kept_bytes()), (vec![4, 6], 4));
    }

    #[test]
    fn a_value_can_grow_but_not_shrink() {
        let mut cache = filled(20, 2, 4);
        for (size, expected) in [(7, 11), (5, 11), (8, 12)] {
            let value = cache.get_growing(&1, |value| usize::from(*value) * size);
            assert_eq!((value.as_deref(), cache.kept_bytes()), (Some(&1), expected));
        }
        cache.drop_oldest(0.0);
        cache.drop_oldest(0.0);
        assert_eq!(cache.kept_bytes(), 0);
    }

    #[test]
    fn a_value_stored_again_replaces_the_first() {
        let mut cache = LimitedCache::new(20);
        cache.store(1, Arc::new(5), 6);
        cache.store(1, Arc::new(6), 3);
        assert_eq!((cache.get(&1).as_deref(), cache.bytes), (Some(&6), 3));
    }
}
