use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

/// Software pixel buffer (`0x00RRGGBB`) scaled for HiDPI displays.
pub struct Canvas {
    width: u32,
    height: u32,
    scale: f32,
    pixels: Vec<u32>,
}

impl Canvas {
    pub fn new(width: u32, height: u32, scale: f32) -> Self {
        let len = (width as usize).saturating_mul(height as usize);
        Self {
            width,
            height,
            scale: scale.max(0.5),
            pixels: vec![0; len],
        }
    }

    pub fn resize(&mut self, width: u32, height: u32, scale: f32) {
        self.width = width;
        self.height = height;
        self.scale = scale.max(0.5);
        let len = (width as usize).saturating_mul(height as usize);
        if self.pixels.len() != len {
            self.pixels.resize(len, 0);
        }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn logical_width(&self) -> f32 {
        self.width as f32 / self.scale
    }

    pub fn logical_height(&self) -> f32 {
        self.height as f32 / self.scale
    }

    pub fn pixels(&self) -> &[u32] {
        &self.pixels
    }

    pub fn clear(&mut self, color: u32) {
        self.pixels.fill(color & 0x00FF_FFFF);
    }

    #[inline]
    pub fn blend_pixel_raw(&mut self, px: i32, py: i32, color: u32, alpha: u8) {
        if alpha == 0 || px < 0 || py < 0 || px >= self.width as i32 || py >= self.height as i32 {
            return;
        }
        let idx = py as usize * self.width as usize + px as usize;
        if alpha == 255 {
            self.pixels[idx] = color & 0x00FF_FFFF;
            return;
        }
        self.pixels[idx] = blend_rgb(self.pixels[idx], color, alpha);
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: u32) {
        self.fill_rect_alpha(x, y, w, h, color, 255);
    }

    pub fn fill_rect_alpha(&mut self, x: f32, y: f32, w: f32, h: f32, color: u32, alpha: u8) {
        if alpha == 0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let x0 = (x * self.scale).round().max(0.0) as i32;
        let y0 = (y * self.scale).round().max(0.0) as i32;
        let x1 = ((x + w) * self.scale).round().min(self.width as f32) as i32;
        let y1 = ((y + h) * self.scale).round().min(self.height as f32) as i32;
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let w_phys = self.width as usize;
        let col = color & 0x00FF_FFFF;
        for py in y0..y1 {
            let row = py as usize * w_phys;
            if alpha == 255 {
                self.pixels[row + x0 as usize..row + x1 as usize].fill(col);
            } else {
                for px in x0..x1 {
                    self.pixels[row + px as usize] =
                        blend_rgb(self.pixels[row + px as usize], col, alpha);
                }
            }
        }
    }

    pub fn fill_rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, color: u32) {
        self.fill_rounded_rect_alpha(x, y, w, h, radius, color, 255);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn fill_rounded_rect_alpha(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        color: u32,
        alpha: u8,
    ) {
        if alpha == 0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let sx = x * self.scale;
        let sy = y * self.scale;
        let sw = w * self.scale;
        let sh = h * self.scale;
        let r = (radius * self.scale).min(sw * 0.5).min(sh * 0.5).max(0.0);

        let x0 = sx.floor().max(0.0) as i32;
        let y0 = sy.floor().max(0.0) as i32;
        let x1 = (sx + sw).ceil().min(self.width as f32) as i32;
        let y1 = (sy + sh).ceil().min(self.height as f32) as i32;
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let cx = sx + sw * 0.5;
        let cy = sy + sh * 0.5;
        let hx = (sw * 0.5 - r).max(0.0);
        let hy = (sh * 0.5 - r).max(0.0);
        let col = color & 0x00FF_FFFF;
        let w_phys = self.width as usize;

        for py in y0..y1 {
            let dy = (py as f32 + 0.5 - cy).abs() - hy;
            let row = py as usize * w_phys;
            for px in x0..x1 {
                let dx = (px as f32 + 0.5 - cx).abs() - hx;
                let d = rounded_box_sdf(dx, dy, r);
                let cov = (0.5 - d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (cov * f32::from(alpha)).round() as u8;
                    if a == 255 {
                        self.pixels[row + px as usize] = col;
                    } else if a > 0 {
                        self.pixels[row + px as usize] =
                            blend_rgb(self.pixels[row + px as usize], col, a);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn stroke_rounded_rect_alpha(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        thickness: f32,
        color: u32,
        alpha: u8,
    ) {
        if alpha == 0 || w <= 0.0 || h <= 0.0 || thickness <= 0.0 {
            return;
        }
        let sx = x * self.scale;
        let sy = y * self.scale;
        let sw = w * self.scale;
        let sh = h * self.scale;
        let r = (radius * self.scale).min(sw * 0.5).min(sh * 0.5).max(0.0);
        let t = (thickness * self.scale).max(0.5);

        let x0 = (sx - 1.0).floor().max(0.0) as i32;
        let y0 = (sy - 1.0).floor().max(0.0) as i32;
        let x1 = (sx + sw + 1.0).ceil().min(self.width as f32) as i32;
        let y1 = (sy + sh + 1.0).ceil().min(self.height as f32) as i32;
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let cx = sx + sw * 0.5;
        let cy = sy + sh * 0.5;
        let hx = (sw * 0.5 - r).max(0.0);
        let hy = (sh * 0.5 - r).max(0.0);
        let col = color & 0x00FF_FFFF;
        let w_phys = self.width as usize;

        for py in y0..y1 {
            let dy = (py as f32 + 0.5 - cy).abs() - hy;
            let row = py as usize * w_phys;
            for px in x0..x1 {
                let dx = (px as f32 + 0.5 - cx).abs() - hx;
                let d_outer = rounded_box_sdf(dx, dy, r);
                let cov_outer = (0.5 - d_outer).clamp(0.0, 1.0);
                let cov_inner = (0.5 - (d_outer + t)).clamp(0.0, 1.0);
                let cov = (cov_outer - cov_inner).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (cov * f32::from(alpha)).round() as u8;
                    if a > 0 {
                        self.pixels[row + px as usize] =
                            blend_rgb(self.pixels[row + px as usize], col, a);
                    }
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, r: f32, color: u32) {
        self.fill_circle_alpha(cx, cy, r, color, 255);
    }

    pub fn fill_circle_alpha(&mut self, cx: f32, cy: f32, r: f32, color: u32, alpha: u8) {
        if alpha == 0 || r <= 0.0 {
            return;
        }
        let scx = cx * self.scale;
        let scy = cy * self.scale;
        let sr = r * self.scale;

        let x0 = (scx - sr - 1.0).floor().max(0.0) as i32;
        let y0 = (scy - sr - 1.0).floor().max(0.0) as i32;
        let x1 = (scx + sr + 1.0).ceil().min(self.width as f32) as i32;
        let y1 = (scy + sr + 1.0).ceil().min(self.height as f32) as i32;
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let col = color & 0x00FF_FFFF;
        let w_phys = self.width as usize;
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - scy;
            let row = py as usize * w_phys;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - scx;
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (sr + 0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (cov * f32::from(alpha)).round() as u8;
                    if a == 255 {
                        self.pixels[row + px as usize] = col;
                    } else if a > 0 {
                        self.pixels[row + px as usize] =
                            blend_rgb(self.pixels[row + px as usize], col, a);
                    }
                }
            }
        }
    }

    pub fn stroke_circle_alpha(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        thickness: f32,
        color: u32,
        alpha: u8,
    ) {
        if alpha == 0 || r <= 0.0 || thickness <= 0.0 {
            return;
        }
        let scx = cx * self.scale;
        let scy = cy * self.scale;
        let sr = r * self.scale;
        let half_t = (thickness * self.scale * 0.5).max(0.35);

        let x0 = (scx - sr - half_t - 1.0).floor().max(0.0) as i32;
        let y0 = (scy - sr - half_t - 1.0).floor().max(0.0) as i32;
        let x1 = (scx + sr + half_t + 1.0).ceil().min(self.width as f32) as i32;
        let y1 = (scy + sr + half_t + 1.0).ceil().min(self.height as f32) as i32;
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let col = color & 0x00FF_FFFF;
        let w_phys = self.width as usize;
        for py in y0..y1 {
            let dy = py as f32 + 0.5 - scy;
            let row = py as usize * w_phys;
            for px in x0..x1 {
                let dx = px as f32 + 0.5 - scx;
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (half_t + 0.5 - (dist - sr).abs()).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (cov * f32::from(alpha)).round() as u8;
                    if a > 0 {
                        self.pixels[row + px as usize] =
                            blend_rgb(self.pixels[row + px as usize], col, a);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_line_aa(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        thickness: f32,
        color: u32,
        alpha: u8,
    ) {
        if alpha == 0 || thickness <= 0.0 {
            return;
        }
        let sx0 = x0 * self.scale;
        let sy0 = y0 * self.scale;
        let sx1 = x1 * self.scale;
        let sy1 = y1 * self.scale;
        let half_t = (thickness * self.scale * 0.5).max(0.4);

        let min_x = (sx0.min(sx1) - half_t - 1.0).floor().max(0.0) as i32;
        let min_y = (sy0.min(sy1) - half_t - 1.0).floor().max(0.0) as i32;
        let max_x = (sx0.max(sx1) + half_t + 1.0).ceil().min(self.width as f32) as i32;
        let max_y = (sy0.max(sy1) + half_t + 1.0).ceil().min(self.height as f32) as i32;
        if max_x <= min_x || max_y <= min_y {
            return;
        }

        let vx = sx1 - sx0;
        let vy = sy1 - sy0;
        let len2 = vx * vx + vy * vy;
        let col = color & 0x00FF_FFFF;
        let w_phys = self.width as usize;

        for py in min_y..max_y {
            let cy = py as f32 + 0.5;
            let row = py as usize * w_phys;
            for px in min_x..max_x {
                let cx = px as f32 + 0.5;
                let t = if len2 > 1e-6 {
                    (((cx - sx0) * vx + (cy - sy0) * vy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = cx - (sx0 + vx * t);
                let dy = cy - (sy0 + vy * t);
                let dist = (dx * dx + dy * dy).sqrt();
                let cov = (half_t + 0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let a = (cov * f32::from(alpha)).round() as u8;
                    if a > 0 {
                        self.pixels[row + px as usize] =
                            blend_rgb(self.pixels[row + px as usize], col, a);
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn blit_sprite(
        &mut self,
        x: f32,
        y: f32,
        pixel_scale: f32,
        cols: usize,
        rows: usize,
        palette: &[u32],
        indices: &[u8],
    ) {
        let w_phys = self.width as i32;
        let h_phys = self.height as i32;
        for row in 0..rows {
            let py0 = ((y + row as f32 * pixel_scale) * self.scale).round() as i32;
            let py1 = ((y + (row + 1) as f32 * pixel_scale) * self.scale).round() as i32;
            if py1 <= 0 || py0 >= h_phys {
                continue;
            }
            for col in 0..cols {
                let pal_idx = indices[row * cols + col] as usize;
                if pal_idx == 0 {
                    continue;
                }
                let color = palette[pal_idx] & 0x00FF_FFFF;
                let px0 = ((x + col as f32 * pixel_scale) * self.scale).round() as i32;
                let px1 = ((x + (col + 1) as f32 * pixel_scale) * self.scale).round() as i32;
                let cy0 = py0.max(0);
                let cy1 = py1.min(h_phys);
                let cx0 = px0.max(0);
                let cx1 = px1.min(w_phys);
                if cx1 <= cx0 || cy1 <= cy0 {
                    continue;
                }
                for py in cy0..cy1 {
                    let base = py as usize * self.width as usize;
                    self.pixels[base + cx0 as usize..base + cx1 as usize].fill(color);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn blit_image_region(
        &mut self,
        dst_x: f32,
        dst_y: f32,
        dst_w: f32,
        dst_h: f32,
        src: &[u32],
        src_w: u32,
        src_h: u32,
        sx_uv: f32,
        sy_uv: f32,
        sw_uv: f32,
        sh_uv: f32,
        radius: f32,
    ) {
        if dst_w <= 0.0
            || dst_h <= 0.0
            || src_w == 0
            || src_h == 0
            || src.len() < (src_w * src_h) as usize
        {
            return;
        }
        let dsx = dst_x * self.scale;
        let dsy = dst_y * self.scale;
        let dsw = dst_w * self.scale;
        let dsh = dst_h * self.scale;
        let r = (radius * self.scale).min(dsw * 0.5).min(dsh * 0.5).max(0.0);

        let x0 = dsx.floor().max(0.0) as i32;
        let y0 = dsy.floor().max(0.0) as i32;
        let x1 = (dsx + dsw).ceil().min(self.width as f32) as i32;
        let y1 = (dsy + dsh).ceil().min(self.height as f32) as i32;
        if x1 <= x0 || y1 <= y0 {
            return;
        }

        let cx = dsx + dsw * 0.5;
        let cy = dsy + dsh * 0.5;
        let hx = (dsw * 0.5 - r).max(0.0);
        let hy = (dsh * 0.5 - r).max(0.0);
        let w_phys = self.width as usize;

        for py in y0..y1 {
            let fy = ((py as f32 + 0.5 - dsy) / dsh).clamp(0.0, 1.0);
            let dy_sdf = (py as f32 + 0.5 - cy).abs() - hy;
            let v_src = (sy_uv + fy * sh_uv).clamp(0.0, src_h as f32 - 1.001);
            let iy0 = v_src.floor() as u32;
            let iy1 = (iy0 + 1).min(src_h - 1);
            let ty = v_src - iy0 as f32;

            let row = py as usize * w_phys;
            for px in x0..x1 {
                let dx_sdf = (px as f32 + 0.5 - cx).abs() - hx;
                let cov = if r > 0.0 {
                    (0.5 - rounded_box_sdf(dx_sdf, dy_sdf, r)).clamp(0.0, 1.0)
                } else if px as f32 + 0.5 >= dsx
                    && px as f32 + 0.5 <= dsx + dsw
                    && py as f32 + 0.5 >= dsy
                    && py as f32 + 0.5 <= dsy + dsh
                {
                    1.0
                } else {
                    0.0
                };
                if cov <= 0.0 {
                    continue;
                }
                let fx = ((px as f32 + 0.5 - dsx) / dsw).clamp(0.0, 1.0);
                let u_src = (sx_uv + fx * sw_uv).clamp(0.0, src_w as f32 - 1.001);
                let ix0 = u_src.floor() as u32;
                let ix1 = (ix0 + 1).min(src_w - 1);
                let tx = u_src - ix0 as f32;

                let c00 = src[(iy0 * src_w + ix0) as usize];
                let c10 = src[(iy0 * src_w + ix1) as usize];
                let c01 = src[(iy1 * src_w + ix0) as usize];
                let c11 = src[(iy1 * src_w + ix1) as usize];
                let sample = bilerp_rgb(c00, c10, c01, c11, tx, ty);

                let a = (cov * 255.0).round() as u8;
                if a == 255 {
                    self.pixels[row + px as usize] = sample;
                } else if a > 0 {
                    self.pixels[row + px as usize] =
                        blend_rgb(self.pixels[row + px as usize], sample, a);
                }
            }
        }
    }

    pub fn write_bmp(&self, path: &Path) -> io::Result<()> {
        let w = self.width as usize;
        let h = self.height as usize;
        let row_bytes = w * 3;
        let pad = (4 - (row_bytes % 4)) % 4;
        let stride = row_bytes + pad;
        let pixel_bytes = stride * h;
        let file_size = 54 + pixel_bytes;

        let mut out = Vec::with_capacity(file_size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(file_size as u32).to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(w as i32).to_le_bytes());
        out.extend_from_slice(&(h as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(pixel_bytes as u32).to_le_bytes());
        out.extend_from_slice(&[0u8; 16]);

        for y in (0..h).rev() {
            let row = y * w;
            for x in 0..w {
                let p = self.pixels[row + x];
                out.push((p & 0xFF) as u8);
                out.push(((p >> 8) & 0xFF) as u8);
                out.push(((p >> 16) & 0xFF) as u8);
            }
            out.resize(out.len() + pad, 0);
        }
        let mut f = File::create(path)?;
        f.write_all(&out)
    }
}

#[inline]
fn rounded_box_sdf(dx: f32, dy: f32, r: f32) -> f32 {
    let qx = dx.max(0.0);
    let qy = dy.max(0.0);
    (qx * qx + qy * qy).sqrt() + dx.min(0.0).max(dy.min(0.0)) - r
}

#[inline]
pub fn blend_rgb(dst: u32, src: u32, alpha: u8) -> u32 {
    let a = u32::from(alpha);
    let inv = 255 - a;
    let sr = (src >> 16) & 0xFF;
    let sg = (src >> 8) & 0xFF;
    let sb = src & 0xFF;
    let dr = (dst >> 16) & 0xFF;
    let dg = (dst >> 8) & 0xFF;
    let db = dst & 0xFF;
    let r = (sr * a + dr * inv + 128) >> 8;
    let g = (sg * a + dg * inv + 128) >> 8;
    let b = (sb * a + db * inv + 128) >> 8;
    (r << 16) | (g << 8) | b
}

#[inline]
pub fn lerp_rgb(c0: u32, c1: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let a = (t * 255.0).round() as u8;
    blend_rgb(c0, c1, a)
}

#[inline]
fn bilerp_rgb(c00: u32, c10: u32, c01: u32, c11: u32, tx: f32, ty: f32) -> u32 {
    let w00 = (1.0 - tx) * (1.0 - ty);
    let w10 = tx * (1.0 - ty);
    let w01 = (1.0 - tx) * ty;
    let w11 = tx * ty;

    let r = (((c00 >> 16) & 0xFF) as f32 * w00
        + ((c10 >> 16) & 0xFF) as f32 * w10
        + ((c01 >> 16) & 0xFF) as f32 * w01
        + ((c11 >> 16) & 0xFF) as f32 * w11)
        .round() as u32;
    let g = (((c00 >> 8) & 0xFF) as f32 * w00
        + ((c10 >> 8) & 0xFF) as f32 * w10
        + ((c01 >> 8) & 0xFF) as f32 * w01
        + ((c11 >> 8) & 0xFF) as f32 * w11)
        .round() as u32;
    let b = ((c00 & 0xFF) as f32 * w00
        + (c10 & 0xFF) as f32 * w10
        + (c01 & 0xFF) as f32 * w01
        + (c11 & 0xFF) as f32 * w11)
        .round() as u32;
    (r.min(255) << 16) | (g.min(255) << 8) | b.min(255)
}
