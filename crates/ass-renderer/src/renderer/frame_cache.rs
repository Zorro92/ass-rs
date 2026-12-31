//! Returning the last frame again while nothing on it changes.

#[cfg(all(feature = "nostd", feature = "software-backend"))]
use alloc::vec::Vec;

use core::hash::{BuildHasher, Hash, Hasher};

use ahash::RandomState;
use ass_core::parser::{Event, Script};

use super::{Frame, RenderContext};
#[cfg(feature = "software-backend")]
use crate::backends::coverage::RenderBitmap;
use crate::pipeline::is_animated;
use crate::pipeline::script_res::hash_settings;
use crate::utils::{FrameTime, PerScript};

/// The last frame drawn, if the events on it stand still: the common case of
/// a subtitle shown across many frames. A frame shares its pixels when it is
/// returned again, as do its bitmaps.
#[derive(Default)]
pub(super) struct FrameCache {
    hasher: RandomState,
    /// The hash of the script's settings.
    settings: PerScript<u64>,
    key: Option<u64>,
    frame: Option<Frame>,
    #[cfg(feature = "software-backend")]
    bitmaps: Option<Vec<RenderBitmap>>,
}

impl FrameCache {
    /// The key of the frame that `events` of `script` make with `context`,
    /// which has the script's fonts, or `None` when it changes with time.
    ///
    /// It is made from what the script says, not from where that is in
    /// memory: a script parsed anew is often at the address of the last one.
    pub(super) fn key(
        &mut self,
        script: &Script,
        events: &[&Event],
        context: &RenderContext,
    ) -> Option<u64> {
        if events.iter().any(|event| is_animated(event)) {
            return None;
        }
        let mut hasher = self.hasher.build_hasher();
        (context.width(), context.height()).hash(&mut hasher);
        (context.storage_res_x(), context.storage_res_y()).hash(&mut hasher);
        context.pixel_aspect_ratio().to_bits().hash(&mut hasher);
        context.fonts().id().hash(&mut hasher);
        let settings = || {
            let mut hasher = self.hasher.build_hasher();
            hash_settings(script, &mut hasher);
            hasher.finish()
        };
        self.settings.of(script, settings).hash(&mut hasher);
        events.hash(&mut hasher);
        Some(hasher.finish())
    }

    /// The last frame at `time`, if it has this `key`.
    pub(super) fn frame(&self, key: Option<u64>, time: FrameTime) -> Option<Frame> {
        let frame = self.frame.as_ref().filter(|_| self.is_last(key))?;
        Some(frame.with_timestamp(time))
    }

    /// Keep `frame` if it has a `key`.
    pub(super) fn store_frame(&mut self, key: Option<u64>, frame: &Frame) {
        self.start(key);
        self.frame = key.map(|_| frame.clone());
    }

    /// The bitmaps of the last frame, if it has this `key`.
    #[cfg(feature = "software-backend")]
    pub(super) fn bitmaps(&self, key: Option<u64>) -> Option<Vec<RenderBitmap>> {
        self.bitmaps.clone().filter(|_| self.is_last(key))
    }

    /// Keep the `bitmaps` of a frame if it has a `key`.
    #[cfg(feature = "software-backend")]
    pub(super) fn store_bitmaps(&mut self, key: Option<u64>, bitmaps: &[RenderBitmap]) {
        self.start(key);
        self.bitmaps = key.map(|_| bitmaps.to_vec());
    }

    /// Forget the last frame, for one that is not kept here.
    pub(super) fn clear(&mut self) {
        self.start(None);
    }

    fn is_last(&self, key: Option<u64>) -> bool {
        key.is_some() && key == self.key
    }

    /// Forget what was kept of another frame than the one with `key`. Where its
    /// events stand depends on the frames before it, so only the last is right.
    fn start(&mut self, key: Option<u64>) {
        if !self.is_last(key) {
            self.key = key;
            self.frame = None;
            #[cfg(feature = "software-backend")]
            {
                self.bitmaps = None;
            }
        }
    }
}
