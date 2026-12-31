//! Event selection and dirty region tracking for incremental rendering

use crate::utils::{EventTimes, FrameTime, PerScript, RenderError};
use ass_core::parser::{Event, Script, Section};

use super::time_index::TimeIndex;

#[cfg(feature = "nostd")]
use alloc::{collections::BTreeSet, vec::Vec};
#[cfg(not(feature = "nostd"))]
use std::collections::HashSet;

/// Tracks active events and dirty regions for optimized rendering
#[derive(Debug, Clone)]
pub struct EventSelector {
    /// Cache of previously active event indices
    #[cfg(not(feature = "nostd"))]
    previous_active: HashSet<usize>,
    #[cfg(feature = "nostd")]
    previous_active: BTreeSet<usize>,

    /// Last rendered timestamp
    last_timestamp: Option<FrameTime>,

    /// Dirty regions that need re-rendering
    dirty_regions: Vec<DirtyRegion>,

    /// Whether to render comment events (for signs and complex effects)
    render_comments: bool,

    /// The times of the script's events
    time_index: PerScript<TimeIndex>,
}

/// A region that needs re-rendering
#[derive(Debug, Clone)]
pub struct DirtyRegion {
    /// X coordinate of the region
    pub x: u32,
    /// Y coordinate of the region
    pub y: u32,
    /// Width of the region
    pub width: u32,
    /// Height of the region
    pub height: u32,
}

/// The events of all `[Events]` sections of a script, one after the other.
struct EventList<'a>(Vec<&'a [Event<'a>]>);

impl<'a> EventList<'a> {
    fn of(script: &'a Script<'a>) -> Self {
        let sections = script.sections().iter();
        let events = sections.filter_map(|section| match section {
            Section::Events(events) => Some(events.as_slice()),
            _ => None,
        });
        Self(events.collect())
    }

    fn iter(&self) -> impl Iterator<Item = &'a Event<'a>> + '_ {
        self.0.iter().copied().flatten()
    }

    fn get(&self, mut index: usize) -> Option<&'a Event<'a>> {
        for events in &self.0 {
            match events.get(index) {
                Some(event) => return Some(event),
                None => index -= events.len(),
            }
        }
        None
    }
}

/// Result of event selection with dirty tracking
#[derive(Debug)]
pub struct ActiveEvents<'a> {
    /// Currently active events
    pub events: Vec<&'a Event<'a>>,
    /// Indices of newly activated events
    pub newly_active: Vec<usize>,
    /// Indices of newly deactivated events
    pub newly_inactive: Vec<usize>,
    /// Whether the frame needs re-rendering
    pub is_dirty: bool,
}

impl EventSelector {
    /// Create a new event selector
    pub fn new() -> Self {
        Self {
            #[cfg(not(feature = "nostd"))]
            previous_active: HashSet::new(),
            #[cfg(feature = "nostd")]
            previous_active: BTreeSet::new(),
            last_timestamp: None,
            dirty_regions: Vec::new(),
            // libass never renders `Comment` events, so default to matching it.
            // `Comment` lines in real scripts hold source text, karaoke templates
            // and disabled alternates — rendering them duplicates/overlaps the
            // real `Dialogue` lines. Opt in via `set_render_comments(true)`.
            render_comments: false,
            time_index: PerScript::default(),
        }
    }

    /// Set whether to render comment events
    pub fn set_render_comments(&mut self, render: bool) {
        self.render_comments = render;
        self.time_index.clear();
    }

    /// The events of `script` that are shown at `time`, in the order of the
    /// script, and their indices.
    fn shown_at<'a>(
        &mut self,
        script: &'a Script<'a>,
        time: FrameTime,
    ) -> (Vec<&'a Event<'a>>, Vec<usize>) {
        let events = EventList::of(script);
        let build = || TimeIndex::build(events.iter(), self.render_comments);
        let indices = self.time_index.of(script, build).shown_at(time);
        let shown = indices.iter().filter_map(|index| events.get(*index));
        (shown.collect(), indices)
    }

    /// The events of `script` that are shown at `time`. Unlike
    /// [`select_active`](Self::select_active), it leaves the tracked changes
    /// alone.
    pub(super) fn events_at<'a>(
        &mut self,
        script: &'a Script<'a>,
        time: FrameTime,
    ) -> Vec<&'a Event<'a>> {
        self.shown_at(script, time).0
    }

    /// Select active events and track changes for incremental rendering.
    ///
    /// An event is active when `start <= time < end` — the start is inclusive and the end is
    /// exclusive, matching libass (`Start <= now < Start + Duration`). The
    /// exclusive end is what stops two events that share a boundary timestamp
    /// (one ending exactly as the next begins) from both rendering for a frame
    /// and stacking on top of each other.
    pub fn select_active<'a>(
        &mut self,
        script: &'a Script<'a>,
        time: impl Into<FrameTime>,
    ) -> Result<ActiveEvents<'a>, RenderError> {
        let time = time.into();
        let (active_events, indices) = self.shown_at(script, time);
        #[cfg(not(feature = "nostd"))]
        let current_active: HashSet<usize> = indices.into_iter().collect();
        #[cfg(feature = "nostd")]
        let current_active: BTreeSet<usize> = indices.into_iter().collect();

        // Track changes for incremental rendering
        let newly_active: Vec<usize> = current_active
            .iter()
            .filter(|idx| !self.previous_active.contains(idx))
            .cloned()
            .collect();

        let newly_inactive: Vec<usize> = self
            .previous_active
            .iter()
            .filter(|idx| !current_active.contains(idx))
            .cloned()
            .collect();

        // Check if re-render is needed
        let is_dirty = !newly_active.is_empty()
            || !newly_inactive.is_empty()
            || self.has_animated_events(&active_events, time)
            || self
                .last_timestamp
                .is_none_or(|last| time.as_ms().abs_diff(last.as_ms()) > 1000);

        // Update state
        self.previous_active = current_active;
        self.last_timestamp = Some(time);

        Ok(ActiveEvents {
            events: active_events,
            newly_active,
            newly_inactive,
            is_dirty,
        })
    }

    /// Check if any events have active animations
    fn has_animated_events(&self, events: &[&Event], time: FrameTime) -> bool {
        for event in events {
            let text = event.text;
            // Check for animation tags
            if text.contains(r"\t(")
                || text.contains(r"\move(")
                || text.contains(r"\fade(")
                || text.contains(r"\fad(")
            {
                return true;
            }
            // Check for karaoke
            let is_karaoke = text.contains(r"\k") || text.contains(r"\K");
            if is_karaoke && EventTimes::of(event).at(time).elapsed_ms > 0 {
                return true;
            }
        }
        false
    }

    /// Add a dirty region for partial re-rendering
    pub fn add_dirty_region(&mut self, x: u32, y: u32, width: u32, height: u32) {
        // Merge overlapping regions for efficiency
        for region in &mut self.dirty_regions {
            if Self::regions_overlap(region, x, y, width, height) {
                // Expand existing region
                let min_x = region.x.min(x);
                let min_y = region.y.min(y);
                let max_x = (region.x + region.width).max(x + width);
                let max_y = (region.y + region.height).max(y + height);
                region.x = min_x;
                region.y = min_y;
                region.width = max_x - min_x;
                region.height = max_y - min_y;
                return;
            }
        }

        self.dirty_regions.push(DirtyRegion {
            x,
            y,
            width,
            height,
        });
    }

    /// Check if two regions overlap
    fn regions_overlap(region: &DirtyRegion, x: u32, y: u32, width: u32, height: u32) -> bool {
        !(x >= region.x + region.width
            || x + width <= region.x
            || y >= region.y + region.height
            || y + height <= region.y)
    }

    /// Get current dirty regions
    pub fn dirty_regions(&self) -> &[DirtyRegion] {
        &self.dirty_regions
    }

    /// Clear dirty regions after rendering
    pub fn clear_dirty_regions(&mut self) {
        self.dirty_regions.clear();
    }

    /// Reset selector state
    pub fn reset(&mut self) {
        self.previous_active.clear();
        self.last_timestamp = None;
        self.dirty_regions.clear();
    }
}

impl Default for EventSelector {
    fn default() -> Self {
        Self::new()
    }
}

/// Legacy function for backward compatibility.
#[allow(dead_code)] // Kept for backward compatibility
pub fn select_active_events<'a>(
    script: &'a Script<'a>,
    time: impl Into<FrameTime>,
) -> Vec<&'a Event<'a>> {
    let mut selector = EventSelector::new();
    selector
        .select_active(script, time)
        .map(|active| active.events)
        .unwrap_or_default()
}
