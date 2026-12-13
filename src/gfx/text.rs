use std::collections::HashMap;

use fontdue::{Font, FontSettings, Metrics};

use super::canvas::Canvas;

static INTER_REGULAR: &[u8] = include_bytes!("../../assets/Inter-Regular-subset.ttf");
static INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/Inter-SemiBold-subset.ttf");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Regular,
    SemiBold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    weight: FontWeight,
    ch: char,
    px_tenths: u16,
}

struct CachedGlyph {
    metrics: Metrics,
    bitmap: Vec<u8>,
}

pub struct TextRenderer {
    regular: Font,
    semibold: Font,
    cache: HashMap<GlyphKey, CachedGlyph>,
}

impl TextRenderer {
    pub fn new() -> Self {
        let regular =
            Font::from_bytes(INTER_REGULAR, FontSettings::default()).expect("load Inter Regular");
        let semibold =
            Font::from_bytes(INTER_SEMIBOLD, FontSettings::default()).expect("load Inter SemiBold");
        Self {
            regular,
            semibold,
            cache: HashMap::with_capacity(256),
        }
    }

    fn font(&self, weight: FontWeight) -> &Font {
        match weight {
            FontWeight::Regular => &self.regular,
            FontWeight::SemiBold => &self.semibold,
        }
    }

    fn get_or_rasterize(&mut self, weight: FontWeight, ch: char, px: f32) -> &CachedGlyph {
        let px_tenths = (px * 10.0).round().clamp(10.0, 2000.0) as u16;
        let key = GlyphKey {
            weight,
            ch,
            px_tenths,
        };
        if !self.cache.contains_key(&key) {
            let (metrics, bitmap) = self.font(weight).rasterize(ch, f32::from(px_tenths) / 10.0);
            self.cache.insert(key, CachedGlyph { metrics, bitmap });
        }
        &self.cache[&key]
    }

    /// Returns `(width_logical, cap_height_logical)` for crisp layout and centering.
    pub fn measure(
        &mut self,
        text: &str,
        size_logical: f32,
        weight: FontWeight,
        scale: f32,
    ) -> (f32, f32) {
        let px = size_logical * scale;
        let mut width_px = 0.0f32;
        for ch in text.chars() {
            let g = self.get_or_rasterize(weight, ch, px);
            width_px += g.metrics.advance_width;
        }
        let cap_px = self.get_or_rasterize(weight, 'H', px).metrics.height as f32;
        (width_px / scale, cap_px / scale)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        x_logical: f32,
        y_top_logical: f32,
        size_logical: f32,
        weight: FontWeight,
        color: u32,
        alpha: u8,
    ) {
        let scale = canvas.scale();
        let px = size_logical * scale;
        let ascent = self
            .font(weight)
            .horizontal_line_metrics(px)
            .map(|m| m.ascent)
            .unwrap_or(px * 0.8);
        let baseline_y = (y_top_logical * scale + ascent).round() as i32;
        self.draw_at_baseline(
            canvas,
            text,
            x_logical * scale,
            baseline_y,
            px,
            weight,
            color,
            alpha,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_centered(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        cx_logical: f32,
        cy_logical: f32,
        size_logical: f32,
        weight: FontWeight,
        color: u32,
        alpha: u8,
    ) {
        let scale = canvas.scale();
        let px = size_logical * scale;
        let (w_log, cap_log) = self.measure(text, size_logical, weight, scale);
        let start_x = (cx_logical - w_log * 0.5) * scale;
        let baseline_y = (cy_logical * scale + cap_log * scale * 0.5).round() as i32;
        self.draw_at_baseline(canvas, text, start_x, baseline_y, px, weight, color, alpha);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_right(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        right_x_logical: f32,
        cy_logical: f32,
        size_logical: f32,
        weight: FontWeight,
        color: u32,
        alpha: u8,
    ) {
        let scale = canvas.scale();
        let px = size_logical * scale;
        let (w_log, cap_log) = self.measure(text, size_logical, weight, scale);
        let start_x = (right_x_logical - w_log) * scale;
        let baseline_y = (cy_logical * scale + cap_log * scale * 0.5).round() as i32;
        self.draw_at_baseline(canvas, text, start_x, baseline_y, px, weight, color, alpha);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_at_baseline(
        &mut self,
        canvas: &mut Canvas,
        text: &str,
        start_x_px: f32,
        baseline_y: i32,
        px: f32,
        weight: FontWeight,
        color: u32,
        alpha: u8,
    ) {
        if alpha == 0 {
            return;
        }
        let mut cursor_x = start_x_px;
        for ch in text.chars() {
            let glyph_top;
            let glyph_left;
            let gw;
            let gh;
            let adv;
            {
                let g = self.get_or_rasterize(weight, ch, px);
                gw = g.metrics.width;
                gh = g.metrics.height;
                glyph_left = cursor_x.round() as i32 + g.metrics.xmin;
                glyph_top = baseline_y - g.metrics.ymin - gh as i32;
                adv = g.metrics.advance_width;

                for row in 0..gh {
                    let py = glyph_top + row as i32;
                    for col in 0..gw {
                        let cov = g.bitmap[row * gw + col];
                        if cov > 0 {
                            let a = ((u16::from(cov) * u16::from(alpha) + 128) >> 8) as u8;
                            canvas.blend_pixel_raw(glyph_left + col as i32, py, color, a);
                        }
                    }
                }
            }
            cursor_x += adv;
        }
    }
}
