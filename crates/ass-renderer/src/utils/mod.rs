//! Utility types and helper functions

mod caches;
mod errors;
mod math;
mod numbers;
mod regions;

pub use caches::{GlyphCache, TextureAtlas};
pub use errors::RenderError;
pub use math::{cubic_bezier, lerp, Matrix3x3, Transform2D};
pub(crate) use numbers::{c_atof, c_atoi, to_i32};
pub use regions::DirtyRegion;
