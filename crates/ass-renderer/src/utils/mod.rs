//! Utility types and helper functions

mod caches;
mod errors;
mod event_times;
mod frame_time;
#[cfg(feature = "software-backend")]
mod limited_cache;
mod math;
mod numbers;
mod regions;

pub use caches::{GlyphCache, TextureAtlas};
pub use errors::RenderError;
pub(crate) use event_times::EventTimes;
pub use frame_time::FrameTime;
#[cfg(feature = "software-backend")]
pub(crate) use limited_cache::LimitedCache;
pub use math::{cubic_bezier, lerp, Matrix3x3, Transform2D};
pub(crate) use numbers::{c_atof, c_atoi, take_float, to_64ths, to_i32};
pub use regions::DirtyRegion;
