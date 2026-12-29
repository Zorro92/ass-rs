//! The bitmaps of an event, sorted by the pass that draws them.

use crate::backends::coverage::RenderBitmap;
use crate::pipeline::DrawPass;

/// The bitmaps of the runs of one event.
#[derive(Default)]
pub(in crate::backends::software) struct EventPasses {
    shadows: Vec<RenderBitmap>,
    borders: Vec<RenderBitmap>,
    fills: Vec<RenderBitmap>,
}

impl EventPasses {
    /// Add `bitmaps` on top of what `pass` draws.
    pub(super) fn extend(
        &mut self,
        pass: DrawPass,
        bitmaps: impl IntoIterator<Item = RenderBitmap>,
    ) {
        match pass {
            DrawPass::Shadow => &mut self.shadows,
            DrawPass::Border => &mut self.borders,
            DrawPass::Fill => &mut self.fills,
        }
        .extend(bitmaps);
    }

    /// Move the event's bitmaps to the end of `bitmaps` in the order they are
    /// drawn, ready for the next event.
    pub(in crate::backends::software) fn finish(&mut self, bitmaps: &mut Vec<RenderBitmap>) {
        bitmaps.append(&mut self.shadows);
        bitmaps.append(&mut self.borders);
        bitmaps.append(&mut self.fills);
    }
}
