//! Rendering context with fonts, resolution, and backend configuration

#[cfg(feature = "nostd")]
use alloc::vec::Vec;

use fontdb::Database as FontDatabase;

use crate::pipeline::font_set::FontSet;
use crate::pipeline::platform_fonts::PlatformFonts;

/// Rendering context containing fonts, resolution, and configuration
#[derive(Clone)]
pub struct RenderContext {
    width: u32,
    height: u32,
    fonts: FontSet,
    playback_res_x: u32,
    playback_res_y: u32,
    storage_res_x: u32,
    storage_res_y: u32,
    frame_rate: f32,
    par: f32,
}

impl RenderContext {
    /// Create a new render context with the given dimensions and the installed
    /// fonts, which are looked for once. A font file is read again for every such
    /// context, see [`with_fonts_of`](Self::with_fonts_of).
    pub fn new(width: u32, height: u32) -> Self {
        Self::with_fonts(width, height, FontSet::system())
    }

    /// Create context with custom font database, which is used instead of the
    /// installed fonts
    pub fn with_font_database(width: u32, height: u32, font_database: FontDatabase) -> Self {
        Self::with_fonts(width, height, FontSet::new(font_database))
    }

    /// Create a context for frames of another size with the fonts of `other`,
    /// also those that were added to it. All else is as in a new context.
    ///
    /// Both share what was read of the fonts. That takes much of the time for the
    /// first frame of a renderer, so a player should keep one context as long as
    /// it runs, and make those for its renderers from that one:
    ///
    /// ```
    /// use ass_renderer::RenderContext;
    ///
    /// let fonts = RenderContext::new(0, 0);
    /// fonts.read_font_names();
    ///
    /// let context = RenderContext::with_fonts_of(&fonts, 1920, 1080);
    /// assert_eq!(context.width(), 1920);
    /// ```
    pub fn with_fonts_of(other: &Self, width: u32, height: u32) -> Self {
        Self::with_fonts(width, height, other.fonts.clone())
    }

    fn with_fonts(width: u32, height: u32, fonts: FontSet) -> Self {
        Self {
            width,
            height,
            fonts,
            playback_res_x: width,
            playback_res_y: height,
            storage_res_x: 0,
            storage_res_y: 0,
            frame_rate: 24.0,
            par: 0.0,
        }
    }

    /// Set playback resolution (from script info)
    pub fn set_playback_resolution(&mut self, x: u32, y: u32) {
        self.playback_res_x = x;
        self.playback_res_y = y;
    }

    /// Set the storage resolution: the size of the video's own picture in
    /// pixels, before it is stretched or scaled to the frame. It scales
    /// `\blur`, `\frx`, `\fry`, and borders and shadows without
    /// `ScaledBorderAndShadow`. While it is 0, the default, the script's
    /// playback resolution is used. A `LayoutResX` and `LayoutResY` in the
    /// script replace it.
    pub fn set_storage_resolution(&mut self, x: u32, y: u32) {
        self.storage_res_x = x;
        self.storage_res_y = y;
    }

    /// Set frame rate
    pub fn set_frame_rate(&mut self, fps: f32) {
        self.frame_rate = fps;
    }

    /// Set the pixel aspect ratio: the width of a pixel over its height, by
    /// which text is stretched. At 0, the default, the video's shape gives it:
    /// the frame's width over its height, over those of the storage
    /// resolution. A script with a `LayoutResX` and `LayoutResY` uses these
    /// instead of both.
    pub fn set_pixel_aspect_ratio(&mut self, par: f32) {
        self.par = par;
    }

    /// Get render width
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Get render height
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Get font database
    pub fn font_database(&self) -> &FontDatabase {
        self.fonts.database()
    }

    /// Get mutable font database. Of two fonts with the same name, the one
    /// loaded first is used: see [`add_fonts`](Self::add_fonts).
    pub fn font_database_mut(&mut self) -> &mut FontDatabase {
        self.fonts.database_mut()
    }

    /// Read the names of all fonts now instead of for the first text. They are
    /// read once for a context and those that share its fonts.
    pub fn read_font_names(&self) {
        self.fonts.names();
    }

    /// Add font files, such as those that come with a video. They are used
    /// before the context's other fonts, as libass does with the fonts it is
    /// given; files that are not fonts are left out.
    pub fn add_fonts(&mut self, files: impl IntoIterator<Item = Vec<u8>>) {
        self.fonts = self.fonts.with_files_first(files);
    }

    /// Have `platform` pick the fonts for text that the fonts a script asks for
    /// don't have. libass asks the platform too, so this is needed for the same
    /// ones.
    pub fn set_platform_fonts(&mut self, platform: impl PlatformFonts + 'static) {
        self.fonts = self.fonts.with_platform(platform);
    }

    pub(crate) const fn fonts(&self) -> &FontSet {
        &self.fonts
    }

    pub(crate) fn set_fonts(&mut self, fonts: FontSet) {
        self.fonts = fonts;
    }

    /// Get playback resolution X
    pub fn playback_res_x(&self) -> u32 {
        self.playback_res_x
    }

    /// Get playback resolution Y
    pub fn playback_res_y(&self) -> u32 {
        self.playback_res_y
    }

    /// Get storage resolution X, 0 if it was not set
    pub fn storage_res_x(&self) -> u32 {
        self.storage_res_x
    }

    /// Get storage resolution Y, 0 if it was not set
    pub fn storage_res_y(&self) -> u32 {
        self.storage_res_y
    }

    /// Get frame rate
    pub fn frame_rate(&self) -> f32 {
        self.frame_rate
    }

    /// Get the pixel aspect ratio, 0 when the video's shape gives it
    pub fn pixel_aspect_ratio(&self) -> f32 {
        self.par
    }

    /// Calculate X scale factor from storage to playback resolution, 1 if the
    /// storage resolution was not set
    pub fn scale_x(&self) -> f32 {
        match self.storage_res_x {
            0 => 1.0,
            storage => self.playback_res_x as f32 / storage as f32,
        }
    }

    /// Calculate Y scale factor from storage to playback resolution, 1 if the
    /// storage resolution was not set
    pub fn scale_y(&self) -> f32 {
        match self.storage_res_y {
            0 => 1.0,
            storage => self.playback_res_y as f32 / storage as f32,
        }
    }

    /// Calculate X scale factor from playback to render resolution
    pub fn render_scale_x(&self) -> f32 {
        self.width as f32 / self.playback_res_x.max(1) as f32
    }

    /// Calculate Y scale factor from playback to render resolution
    pub fn render_scale_y(&self) -> f32 {
        self.height as f32 / self.playback_res_y.max(1) as f32
    }
}

impl Default for RenderContext {
    fn default() -> Self {
        Self::new(1920, 1080)
    }
}
