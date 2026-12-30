//! Moving the events of a frame apart, as libass's `fix_collisions` does.

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

use core::hash::{BuildHasher, Hasher};

use ahash::AHashMap;
use ass_core::parser::{Event, Script};

use crate::collision::{BoundingBox, CollisionResolver, PositionedEvent};
use crate::pipeline::script_res::hash_settings;
use crate::renderer::RenderContext;

/// Keeps events clear of each other, each in the same place for as long as
/// it is shown.
#[derive(Default)]
pub(super) struct Stacking {
    resolver: CollisionResolver,
    /// The box of every event placed so far, by its key.
    places: AHashMap<u64, BoundingBox>,
    /// The size of the frame and the settings of the script that the places hold
    /// for.
    scene: ((u32, u32), u64),
}

impl Stacking {
    /// Forget every place when the size of the frame changes.
    pub(super) fn set_frame(&mut self, context: &RenderContext) {
        self.set_scene(((context.width(), context.height()), self.scene.1));
    }

    /// Forget every place when `script` has other styles or another header than
    /// the last one.
    pub(super) fn set_script(&mut self, script: &Script) {
        let mut hasher = self.places.hasher().build_hasher();
        hash_settings(script, &mut hasher);
        self.set_scene((self.scene.0, hasher.finish()));
    }

    fn set_scene(&mut self, scene: ((u32, u32), u64)) {
        if self.scene != scene {
            self.scene = scene;
            self.places.clear();
        }
    }

    /// The key of `event`, made from what it says, so that it stays the same
    /// when the script around it changes.
    pub(super) fn key(&self, event: &Event) -> u64 {
        self.places.hasher().hash_one((
            (event.layer, event.start, event.end),
            (event.style, event.name),
            (event.margin_l, event.margin_r, event.margin_v),
            (event.effect, event.text),
        ))
    }

    /// Place the events of a frame, given in drawing order with their keys,
    /// and return how far each one moves down. Events placed in an earlier
    /// frame go back there, unless their height has changed or the room is
    /// taken; the others make room for those and for each other.
    pub(super) fn place(&mut self, mut events: Vec<(u64, PositionedEvent)>) -> Vec<f32> {
        self.resolver.clear();
        for i in 1..events.len() {
            while events[..i].iter().any(|(key, _)| *key == events[i].0) {
                events[i].0 = events[i].0.wrapping_add(1);
            }
        }
        let mut shifts = vec![None; events.len()];
        for ((key, event), shift) in events.iter().zip(&mut shifts) {
            let Some(&place) = self.places.get(key) else {
                continue;
            };
            let mut placed = event.clone();
            placed.bbox = place;
            if place.height == event.bbox.height && !self.resolver.is_blocked(&placed) {
                self.resolver.add_fixed(placed);
                *shift = Some(place.y - event.bbox.y);
            }
        }
        events
            .into_iter()
            .zip(shifts)
            .map(|((key, event), shift)| {
                shift.unwrap_or_else(|| {
                    let start = event.bbox.y;
                    let place = self.resolver.find_position(event);
                    self.places.insert(key, place);
                    place.y - start
                })
            })
            .collect()
    }
}
