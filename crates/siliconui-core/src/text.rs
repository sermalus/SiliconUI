use crate::css::{Color, TextAlignMode, WhiteSpaceMode};
use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap,
};
use std::io::Cursor;
use tiny_skia::{Pixmap, PixmapMut};

pub struct TextEngine {
    pub font_system: FontSystem,
    pub swash_cache: SwashCache,
    loaded_families: Vec<String>,
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEngine {
    pub fn new() -> Self {
        let mut font_system = FontSystem::new();
        // Ensure a usable system fallback font exists even before addon fonts load
        font_system.db_mut().load_system_fonts();
        Self {
            font_system,
            swash_cache: SwashCache::new(),
            loaded_families: Vec::new(),
        }
    }

    pub fn load_font_bytes(&mut self, _family_hint: &str, raw: &[u8]) -> Result<usize, String> {
        // Transparently decompress .woff2 if magic header "wOF2" is present
        let owned;
        let bytes = if raw.len() >= 4 && &raw[..4] == b"wOF2" {
            let mut cur = Cursor::new(raw);
            owned = woff2_patched::convert_woff2_to_ttf(&mut cur)
                .map_err(|e| format!("woff2 decode failed: {e:?}"))?;
            owned.as_slice()
        } else {
            raw
        };
        let before = self.font_system.db().faces().count();
        self.font_system.db_mut().load_font_data(bytes.to_vec());
        let after = self.font_system.db().faces().count();
        if after > before {
            let new_fams: Vec<String> = self
                .font_system
                .db()
                .faces()
                .skip(before)
                .flat_map(|info| info.families.iter().map(|(f, _)| f.clone()))
                .collect();
            for fam in new_fams {
                if !self.loaded_families.contains(&fam) {
                    self.loaded_families.push(fam);
                }
            }
            Ok(after - before)
        } else {
            Err("No font faces found in buffer".to_string())
        }
    }

    pub fn loaded_families(&self) -> &[String] {
        &self.loaded_families
    }

    pub fn measure(
        &mut self,
        text: &str,
        family: &str,
        font_size: f32,
        font_weight: u16,
        line_height: f32,
        max_width: Option<f32>,
        white_space: WhiteSpaceMode,
    ) -> (f32, f32) {
        if text.is_empty() {
            return (0.0, line_height.max(font_size));
        }
        let metrics = Metrics::new(font_size.max(6.0), line_height.max(font_size));
        let mut buf = Buffer::new(&mut self.font_system, metrics);
        let wrap = if white_space == WhiteSpaceMode::NoWrap {
            Wrap::None
        } else {
            Wrap::WordOrGlyph
        };
        buf.set_wrap(&mut self.font_system, wrap);
        buf.set_size(&mut self.font_system, max_width, None);
        let fam = if family.is_empty() || family == "sans-serif" {
            Family::SansSerif
        } else if family == "monospace" {
            Family::Monospace
        } else if family == "serif" {
            Family::Serif
        } else {
            Family::Name(family)
        };
        let attrs = Attrs::new().family(fam).weight(Weight(font_weight));
        buf.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut self.font_system, false);

        let mut max_w = 0.0f32;
        let mut total_h = 0.0f32;
        for run in buf.layout_runs() {
            max_w = max_w.max(run.line_w);
            total_h = total_h.max(run.line_top + run.line_height);
        }
        if total_h <= 0.0 {
            total_h = line_height.max(font_size);
        }
        (max_w.ceil(), total_h.ceil())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text(
        &mut self,
        pixmap: &mut PixmapMut<'_>,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        family: &str,
        font_size: f32,
        font_weight: u16,
        line_height: f32,
        color: Color,
        opacity: f32,
        align: TextAlignMode,
        white_space: WhiteSpaceMode,
        clip_rect: Option<[f32; 4]>,
    ) {
        if text.is_empty() || w <= 0.5 || h <= 0.5 {
            return;
        }
        let metrics = Metrics::new(font_size.max(6.0), line_height.max(font_size));
        let mut buf = Buffer::new(&mut self.font_system, metrics);
        let wrap = if white_space == WhiteSpaceMode::NoWrap {
            Wrap::None
        } else {
            Wrap::WordOrGlyph
        };
        buf.set_wrap(&mut self.font_system, wrap);
        buf.set_size(&mut self.font_system, Some(w.max(1.0)), Some(h.max(1.0) + line_height));

        let fam = if family.is_empty() || family == "sans-serif" {
            Family::SansSerif
        } else if family == "monospace" {
            Family::Monospace
        } else if family == "serif" {
            Family::Serif
        } else {
            Family::Name(family)
        };
        let attrs = Attrs::new().family(fam).weight(Weight(font_weight));
        buf.set_text(&mut self.font_system, text, attrs, Shaping::Advanced);
        buf.shape_until_scroll(&mut self.font_system, false);

        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;
        let data = pixmap.data_mut();

        let (cl, ct, cr, cb) = if let Some(c) = clip_rect {
            (c[0].max(0.0) as i32, c[1].max(0.0) as i32, c[2].min(pw as f32) as i32, c[3].min(ph as f32) as i32)
        } else {
            (0, 0, pw, ph)
        };

        let rgba = color.to_rgba8();
        let base_a = (color.a * opacity).clamp(0.0, 1.0);

        for run in buf.layout_runs() {
            let line_offset_x = match align {
                TextAlignMode::Left => 0.0,
                TextAlignMode::Center => ((w - run.line_w) * 0.5).max(0.0),
                TextAlignMode::Right => (w - run.line_w).max(0.0),
            };
            let run_y = y + run.line_y;
            let run_x = x + line_offset_x;

            // Draw individual glyphs with accurate alignment & clip
            for glyph in run.glyphs {
                let physical = glyph.physical((run_x, run_y), 1.0);
                let Some(img) = self.swash_cache.get_image(&mut self.font_system, physical.cache_key) else {
                    continue;
                };
                let gx0 = physical.x + img.placement.left;
                let gy0 = physical.y - img.placement.top;
                let iw = img.placement.width as i32;
                let ih = img.placement.height as i32;

                match img.content {
                    cosmic_text::SwashContent::Mask => {
                        for row in 0..ih {
                            let dy = gy0 + row;
                            if dy < ct || dy >= cb {
                                continue;
                            }
                            for col in 0..iw {
                                let dx = gx0 + col;
                                if dx < cl || dx >= cr {
                                    continue;
                                }
                                let cov = img.data[(row * iw + col) as usize] as f32 / 255.0;
                                let a = cov * base_a;
                                if a <= 0.002 {
                                    continue;
                                }
                                blend_premul(data, pw, dx, dy, rgba[0], rgba[1], rgba[2], a);
                            }
                        }
                    }
                    cosmic_text::SwashContent::Color => {
                        for row in 0..ih {
                            let dy = gy0 + row;
                            if dy < ct || dy >= cb {
                                continue;
                            }
                            for col in 0..iw {
                                let dx = gx0 + col;
                                if dx < cl || dx >= cr {
                                    continue;
                                }
                                let idx = ((row * iw + col) * 4) as usize;
                                let r = img.data[idx];
                                let g = img.data[idx + 1];
                                let b = img.data[idx + 2];
                                let a = (img.data[idx + 3] as f32 / 255.0) * opacity;
                                if a <= 0.002 {
                                    continue;
                                }
                                blend_premul(data, pw, dx, dy, r, g, b, a);
                            }
                        }
                    }
                    cosmic_text::SwashContent::SubpixelMask => {
                        for row in 0..ih {
                            let dy = gy0 + row;
                            if dy < ct || dy >= cb {
                                continue;
                            }
                            for col in 0..iw {
                                let dx = gx0 + col;
                                if dx < cl || dx >= cr {
                                    continue;
                                }
                                let idx = ((row * iw + col) * 3) as usize;
                                let cov = ((img.data[idx] as u16
                                    + img.data[idx + 1] as u16
                                    + img.data[idx + 2] as u16) as f32)
                                    / (3.0 * 255.0);
                                let a = cov * base_a;
                                if a <= 0.002 {
                                    continue;
                                }
                                blend_premul(data, pw, dx, dy, rgba[0], rgba[1], rgba[2], a);
                            }
                        }
                    }
                }
            }
            // Only break? No, loop covers all runs — wait, we accidentally called buf.draw inside loop!
            // Remove that redundant call in next line edit.
        }
    }
}

#[inline]
fn blend_premul(data: &mut [u8], stride_px: i32, x: i32, y: i32, sr: u8, sg: u8, sb: u8, sa: f32) {
    let idx = ((y * stride_px + x) * 4) as usize;
    let inv = 1.0 - sa;
    let dr = data[idx] as f32;
    let dg = data[idx + 1] as f32;
    let db = data[idx + 2] as f32;
    let da = data[idx + 3] as f32;
    data[idx] = (sr as f32 * sa + dr * inv).clamp(0.0, 255.0) as u8;
    data[idx + 1] = (sg as f32 * sa + dg * inv).clamp(0.0, 255.0) as u8;
    data[idx + 2] = (sb as f32 * sa + db * inv).clamp(0.0, 255.0) as u8;
    data[idx + 3] = (sa * 255.0 + da * inv).clamp(0.0, 255.0) as u8;
}

#[allow(dead_code)]
fn _unused_pixmap(_p: &Pixmap) {}
