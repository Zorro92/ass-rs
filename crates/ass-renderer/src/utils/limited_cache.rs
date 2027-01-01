//! Values kept between frames, within a limit on the memory they take.
//!
//! The values used last are kept in two halves. When the newer half is full it
//! becomes the older one, and what was not used since the last time is dropped.
//!
//! That only happens when the owner of a cache trims it. As in libass, those of
//! masks are trimmed between frames. A frame that needs more than the limit
//! would otherwise lose the masks that it is yet to draw, which are the ones
//! that the last frame drew, and make all of them again every time.

use std::borrow::Borrow;
use std::hash::Hash;
use std::sync::Arc;

use ahash::AHashMap;

use crate::cache::KeptBytes;

/// A value and the bytes it takes.
type Entry<V> = (Arc<V>, usize);

/// The values used last, each found by its key. Whoever adds some has to
/// [`trim`](Self::trim) it now and then.
pub(crate) struct LimitedCache<K, V> {
    newer: AHashMap<K, Entry<V>>,
    older: AHashMap<K, Entry<V>>,
    /// The bytes that the newer half takes.
    bytes: usize,
    /// The bytes that the older half takes.
    older_bytes: usize,
    /// The bytes that each half may take once it is trimmed.
    half: usize,
}

impl<K: Eq + Hash, V> LimitedCache<K, V> {
    /// An empty cache for values of `max_bytes` together.
    pub(crate) fn new(max_bytes: usize) -> Self {
        Self {
            newer: AHashMap::new(),
            older: AHashMap::new(),
            bytes: 0,
            older_bytes: 0,
            half: max_bytes / 2,
        }
    }

    /// The bytes that the values take.
    pub(crate) const fn kept_bytes(&self) -> KeptBytes {
        KeptBytes {
            all: self.bytes + self.older_bytes,
            used: self.bytes,
        }
    }

    /// Drop the values that were not used lately if all of them take more than
    /// the limit. Without any use since the last time, there is nothing to tell
    /// them from the others, and all of them stay.
    pub(crate) fn trim(&mut self) {
        if self.bytes > 0 && self.kept_bytes().is_beyond(self.half * 2) {
            self.drop_unused();
        }
    }

    /// Drop the values that were not used since the last time.
    pub(crate) fn drop_unused(&mut self) {
        self.older = std::mem::take(&mut self.newer);
        self.older_bytes = std::mem::take(&mut self.bytes);
    }

    /// Drop all values.
    pub(crate) fn clear(&mut self) {
        *self = Self::new(self.half * 2);
    }

    /// The value for `key`, if it is still kept.
    pub(crate) fn get<Q>(&mut self, key: &Q) -> Option<Arc<V>>
    where
        K: Borrow<Q>,
        Q: Eq + Hash + ?Sized,
    {
        if let Some((value, _)) = self.newer.get(key) {
            return Some(Arc::clone(value));
        }
        let (key, (value, size)) = self.older.remove_entry(key)?;
        self.older_bytes -= size;
        self.store(key, Arc::clone(&value), size);
        Some(value)
    }

    /// Keep `value`, of `size` bytes, for `key`.
    pub(crate) fn store(&mut self, key: K, value: Arc<V>, size: usize) {
        self.bytes += size;
        if let Some((_, replaced)) = self.newer.insert(key, (value, size)) {
            self.bytes -= replaced;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, KeptBytes, LimitedCache};

    /// The keys from 0 to 9 that `cache` still has a mask for.
    fn kept(cache: &LimitedCache<u8, u8>) -> Vec<u8> {
        let has = |key: &u8| cache.newer.contains_key(key) || cache.older.contains_key(key);
        (0..10).filter(has).collect()
    }

    #[test]
    fn the_values_used_last_are_kept() {
        let mut cache = LimitedCache::new(20);
        for key in 0..3 {
            cache.store(key, Arc::new(key), 4);
            cache.trim();
        }
        assert_eq!(kept(&cache), [0, 1, 2]);
        assert_eq!(cache.get(&0).as_deref(), Some(&0));
        for key in 3..5 {
            cache.store(key, Arc::new(key), 4);
            cache.trim();
        }
        assert_eq!(kept(&cache), [0, 3, 4]);
        assert!(cache.get(&1).is_none());
    }

    #[test]
    fn a_trimmed_cache_is_within_its_limit_or_keeps_only_what_was_used() {
        let mut cache = LimitedCache::new(100);
        for round in 0..50_u8 {
            cache.store(round % 10, Arc::new(round), usize::from(round % 7) * 8);
            cache.get(&(round % 3));
            cache.trim();
            let halves = [&cache.newer, &cache.older];
            let sizes = halves.map(|half| half.values().map(|(_, size)| size).sum::<usize>());
            assert_eq!(sizes, [cache.bytes, cache.older_bytes]);
            assert!(sizes[0] == 0 || !cache.kept_bytes().is_beyond(100));
        }
    }

    /// All of them are drawn again in the next frame.
    #[test]
    fn a_frame_beyond_the_limit_keeps_what_it_uses() {
        let mut cache = LimitedCache::new(20);
        for _ in 0..3 {
            cache.trim();
            for key in 0..8 {
                if cache.get(&key).is_none() {
                    cache.store(key, Arc::new(key), 6);
                }
            }
            assert_eq!(cache.kept_bytes(), KeptBytes { all: 48, used: 48 });
        }
        for _ in 0..2 {
            cache.trim();
            assert_eq!(cache.kept_bytes(), KeptBytes { all: 48, used: 0 });
        }
        assert!(cache.get(&5).is_some());
        cache.trim();
        assert_eq!(kept(&cache), [5]);
    }

    #[test]
    fn values_that_were_used_are_not_dropped() {
        let mut cache = LimitedCache::new(100);
        for key in 0..3 {
            cache.store(key, Arc::new(key), 4);
        }
        cache.drop_unused();
        assert!(cache.get(&1).is_some());
        let (all, used) = (12, 4);
        assert_eq!(cache.kept_bytes(), KeptBytes { all, used });
        cache.drop_unused();
        assert_eq!(kept(&cache), [1]);
        assert_eq!(cache.kept_bytes(), KeptBytes { all: 4, used: 0 });
    }

    #[test]
    fn a_value_stored_again_replaces_the_first() {
        let mut cache = LimitedCache::new(20);
        cache.store(1, Arc::new(5), 6);
        cache.store(1, Arc::new(6), 3);
        assert_eq!((cache.get(&1).as_deref(), cache.bytes), (Some(&6), 3));
    }
}
