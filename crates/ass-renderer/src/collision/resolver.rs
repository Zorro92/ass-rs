//! Collision resolvers for subtitle positioning

#[cfg(feature = "nostd")]
use alloc::vec::Vec;
#[cfg(not(feature = "nostd"))]
use std::vec::Vec;

use super::{BoundingBox, CollisionDetector, PositionedEvent};

/// Collision resolver for subtitle positioning
#[derive(Default)]
pub struct CollisionResolver {
    positioned_events: Vec<PositionedEvent>,
}

impl CollisionResolver {
    /// Create a new collision resolver
    pub fn new() -> Self {
        Self::default()
    }

    /// Clear all positioned events
    pub fn clear(&mut self) {
        self.positioned_events.clear();
    }

    /// Add a positioned event that won't be moved
    pub fn add_fixed(&mut self, event: PositionedEvent) {
        self.positioned_events.push(event);
    }

    /// Whether `event` overlaps an already-placed event of its layer. Boxes
    /// that only touch do not overlap.
    pub fn is_blocked(&self, event: &PositionedEvent) -> bool {
        self.blocking(event, &event.bbox).next().is_some()
    }

    /// The already-placed boxes that `event` would overlap at `bbox`.
    fn blocking<'a>(
        &'a self,
        event: &PositionedEvent,
        bbox: &'a BoundingBox,
    ) -> impl Iterator<Item = &'a BoundingBox> {
        let layer = event.layer;
        self.positioned_events
            .iter()
            .filter(move |placed| placed.layer == layer && placed.bbox.intersects(bbox))
            .map(|placed| &placed.bbox)
    }

    /// Resolve collisions by stacking the event away from its alignment margin:
    /// bottom-aligned events (1-3) move up, top/middle (4-9) move down, until the
    /// event no longer overlaps any already-placed same-layer event. This matches
    /// libass "Normal" collisions, where earlier events keep the margin position
    /// and later events stack past them, without a gap and past the edge of the
    /// frame if need be. The resolved box is recorded so that subsequent events
    /// stack against it.
    pub fn find_position(&mut self, mut event: PositionedEvent) -> BoundingBox {
        let push_down = !matches!(event.alignment, 1..=3);
        let mut bbox = event.bbox;

        // Each iteration clears at least one overlap, so the placed-event count
        // bounds the number of repositions needed.
        for _ in 0..=self.positioned_events.len() {
            let blocking = self.blocking(&event, &bbox);
            let free = if push_down {
                blocking.map(|b| b.y + b.height).reduce(f32::max)
            } else {
                blocking.map(|b| b.y - bbox.height).reduce(f32::min)
            };
            let Some(y) = free else {
                break;
            };
            bbox.y = y;
        }

        event.bbox = bbox;
        self.positioned_events.push(event);
        bbox
    }

    /// Get all positioned events
    pub fn positioned_events(&self) -> &[PositionedEvent] {
        &self.positioned_events
    }
}

/// Smart collision system with priority-based resolution
pub struct SmartCollisionResolver {
    resolver: CollisionResolver,
    priority_threshold: i32,
}

impl SmartCollisionResolver {
    /// Create a new smart collision resolver
    pub fn new() -> Self {
        Self {
            resolver: CollisionResolver::new(),
            priority_threshold: 100,
        }
    }

    /// Process events with smart collision resolution
    pub fn process_events(&mut self, events: &mut [PositionedEvent]) {
        // Sort by priority (lower priority = can be moved)
        events.sort_by_key(|e| -e.priority);

        self.resolver.clear();

        for event in events.iter_mut() {
            if event.priority >= self.priority_threshold {
                // High priority - don't move
                self.resolver.add_fixed(event.clone());
            } else {
                // Low priority - can be repositioned
                let new_bbox = self.resolver.find_position(event.clone());
                event.bbox = new_bbox;
            }
        }
    }

    /// Set the priority threshold
    pub fn set_priority_threshold(&mut self, threshold: i32) {
        self.priority_threshold = threshold;
    }
}

impl Default for SmartCollisionResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl CollisionDetector for SmartCollisionResolver {
    fn check_collision(&self, bbox: &BoundingBox, existing: &[BoundingBox]) -> bool {
        existing.iter().any(|e| bbox.intersects(e))
    }

    fn find_free_position(
        &self,
        bbox: &BoundingBox,
        existing: &[BoundingBox],
        bounds: &BoundingBox,
    ) -> Option<(f32, f32)> {
        // Try multiple positions to find a free spot
        let step = 10.0; // Search step size

        // First try moving down
        for y_offset in (0..20).map(|i| i as f32 * step) {
            let test_y = bbox.y + y_offset;
            if test_y + bbox.height <= bounds.height {
                let test_bbox = BoundingBox::new(bbox.x, test_y, bbox.width, bbox.height);
                if !self.check_collision(&test_bbox, existing) {
                    return Some((bbox.x, test_y));
                }
            }
        }

        // Then try moving up
        for y_offset in (1..20).map(|i| i as f32 * step) {
            let test_y = bbox.y - y_offset;
            if test_y >= 0.0 {
                let test_bbox = BoundingBox::new(bbox.x, test_y, bbox.width, bbox.height);
                if !self.check_collision(&test_bbox, existing) {
                    return Some((bbox.x, test_y));
                }
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_collision_resolver() {
        let mut resolver = CollisionResolver::new();

        let event1 = PositionedEvent {
            bbox: BoundingBox::new(100.0, 900.0, 200.0, 50.0),
            layer: 0,
            margin_v: 10,
            margin_l: 10,
            margin_r: 10,
            alignment: 2,
            priority: 100,
        };

        let event2 = PositionedEvent {
            bbox: BoundingBox::new(100.0, 900.0, 200.0, 50.0),
            layer: 0,
            margin_v: 10,
            margin_l: 10,
            margin_r: 10,
            alignment: 2,
            priority: 50,
        };

        resolver.add_fixed(event1);
        let new_pos = resolver.find_position(event2);

        // The second event moves up until it touches the first one.
        assert_eq!(new_pos.y, 850.0);
    }
}
