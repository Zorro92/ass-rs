//! Utility types and helper functions

mod caches;
mod errors;
mod event_times;
mod frame_time;
mod limited_cache;
mod math;
mod numbers;
mod per_script;
mod regions;

pub use caches::{GlyphCache, TextureAtlas};
pub use errors::RenderError;
pub(crate) use event_times::{EventTimes, Moment};
pub use frame_time::FrameTime;
pub(crate) use limited_cache::{after_trimming, LimitedCache};
pub use math::{cubic_bezier, lerp, Matrix3x3, Transform2D};
pub(crate) use numbers::{c_atof, c_atoi, nearest_whole, take_float, to_64ths, to_i32};
pub(crate) use per_script::PerScript;
pub use regions::DirtyRegion;
