use crate::games::{GameId, Header};
use crate::gfx::canvas::Canvas;
use crate::gfx::text::{FontWeight, TextRenderer};
use crate::ui::theme;

pub const TITLEBAR_H: f32 = 32.0;

const DOT_Y: f32 = 16.0;
const DOT_R: f32 = 5.8;
const DOT_HIT_R2: f32 = 72.0;
const RED_X: f32 = 16.0;
const YELLOW_X: f32 = 36.0;
const GREEN_X: f32 = 56.0;

const TAB_PILL_X: f32 = 68.0;
const TAB_PILL_Y: f32 = 6.0;
const TAB_PILL_H: f32 = 20.0;
const TAB_WIDTHS: [f32; 4] = [32.0, 44.0, 38.0, 42.0];
const TAB_PAD: f32 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeHit {
    Red,
    Yellow,
    Green,
    Tab(GameId),
    DragBar,
    Content,
}

pub fn hit_test(x: f32, y: f32) -> ChromeHit {
    if y > TITLEBAR_H {
        return ChromeHit::Content;
    }

    let dy = y - DOT_Y;
    for (cx, hit) in [
        (RED_X, ChromeHit::Red),
        (YELLOW_X, ChromeHit::Yellow),
        (GREEN_X, ChromeHit::Green),
    ] {
        let dx = x - cx;
        if dx * dx + dy * dy <= DOT_HIT_R2 {
            return hit;
        }
    }

    if (TAB_PILL_Y..=TAB_PILL_Y + TAB_PILL_H).contains(&y) {
        let mut tx = TAB_PILL_X + TAB_PAD;
        for (i, w) in TAB_WIDTHS.iter().enumerate() {
            if x >= tx
                && x <= tx + *w
                && let Some(id) = GameId::from_u8(i as u8)
            {
                return ChromeHit::Tab(id);
            }
            tx += *w + 2.0;
        }
    }

    ChromeHit::DragBar
}

pub fn is_interactive_hit(hit: ChromeHit) -> bool {
    matches!(
        hit,
        ChromeHit::Red | ChromeHit::Yellow | ChromeHit::Green | ChromeHit::Tab(_)
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_chrome(
    canvas: &mut Canvas,
    text: &mut TextRenderer,
    active_game: GameId,
    pinned: bool,
    paused: bool,
    ghost_mode: bool,
    opacity_pct: u8,
    hover: Option<ChromeHit>,
    header: &Header,
) {
    let w = canvas.logical_width();

    // Subtle 1px divider below title bar
    canvas.fill_rect(0.0, TITLEBAR_H, w, 1.0, theme::DIVIDER);

    // Signature Ghost Mode mint accent strip across top rim
    if ghost_mode {
        canvas.fill_rect(0.0, 0.0, w, 2.0, theme::ACCENT);
    }

    // Traffic lights
    let show_glyphs = matches!(
        hover,
        Some(ChromeHit::Red | ChromeHit::Yellow | ChromeHit::Green)
    );
    draw_traffic_lights(canvas, pinned, paused, show_glyphs);

    // Segmented game tabs pill (with signature FloatPlay Mint indicator bar)
    let gap_total = (TAB_WIDTHS.len().saturating_sub(1) as f32) * 2.0;
    let total_tabs_w = TAB_WIDTHS.iter().sum::<f32>() + gap_total + TAB_PAD * 2.0;
    canvas.fill_rounded_rect(
        TAB_PILL_X,
        TAB_PILL_Y,
        total_tabs_w,
        TAB_PILL_H,
        6.0,
        theme::SURFACE,
    );

    let mut tx = TAB_PILL_X + TAB_PAD;
    for (i, tab_w) in TAB_WIDTHS.iter().enumerate() {
        let id = GameId::from_u8(i as u8).expect("valid tab id");
        let is_active = id == active_game;
        let is_hovered = hover == Some(ChromeHit::Tab(id));
        if is_active {
            canvas.fill_rounded_rect(
                tx,
                TAB_PILL_Y + 2.0,
                *tab_w,
                TAB_PILL_H - 4.0,
                4.5,
                theme::SURFACE_ELEVATED,
            );
            // Tiny mint brand indicator bar under active tab label
            let ind_w = (*tab_w * 0.42).max(10.0);
            canvas.fill_rounded_rect(
                tx + (*tab_w - ind_w) * 0.5,
                TAB_PILL_Y + TAB_PILL_H - 2.7,
                ind_w,
                1.4,
                0.7,
                theme::ACCENT,
            );
        } else if is_hovered {
            canvas.fill_rounded_rect_alpha(
                tx,
                TAB_PILL_Y + 2.0,
                *tab_w,
                TAB_PILL_H - 4.0,
                4.5,
                theme::SURFACE_ELEVATED,
                120,
            );
        }
        let col = if is_active {
            theme::TEXT
        } else if is_hovered {
            theme::TEXT_DIM
        } else {
            theme::MUTED
        };
        text.draw_centered(
            canvas,
            id.label(),
            tx + *tab_w * 0.5,
            TAB_PILL_Y + TAB_PILL_H * 0.5 - if is_active { 1.2 } else { 0.0 },
            11.0,
            if is_active {
                FontWeight::SemiBold
            } else {
                FontWeight::Regular
            },
            col,
            255,
        );
        tx += *tab_w + 2.0;
    }

    // Right-aligned header stats + optional GHOST/opacity pill (guarded against overlapping tabs)
    let right_x = w - 14.0;
    let tabs_end_x = TAB_PILL_X + total_tabs_w;
    let avail_w = (right_x - tabs_end_x - 10.0).max(0.0);
    let mut used_w = 0.0f32;

    if !header.primary.is_empty() {
        let (pw, _) = text.measure(&header.primary, 12.5, FontWeight::SemiBold, canvas.scale());
        text.draw_right(
            canvas,
            &header.primary,
            right_x,
            TITLEBAR_H * 0.5,
            12.5,
            FontWeight::SemiBold,
            theme::TEXT,
            255,
        );
        used_w = pw;
        if !header.secondary.is_empty() {
            let (sw, _) =
                text.measure(&header.secondary, 11.0, FontWeight::Regular, canvas.scale());
            if used_w + 8.0 + sw <= avail_w {
                text.draw_right(
                    canvas,
                    &header.secondary,
                    right_x - used_w - 8.0,
                    TITLEBAR_H * 0.5,
                    11.0,
                    FontWeight::Regular,
                    theme::MUTED,
                    255,
                );
                used_w += 8.0 + sw;
            }
        }
    } else if !header.secondary.is_empty() {
        let (sw, _) = text.measure(&header.secondary, 11.0, FontWeight::Regular, canvas.scale());
        if sw <= avail_w {
            text.draw_right(
                canvas,
                &header.secondary,
                right_x,
                TITLEBAR_H * 0.5,
                11.0,
                FontWeight::Regular,
                theme::MUTED,
                255,
            );
            used_w = sw;
        }
    }

    // Status pill when Ghost Mode or custom transparency is active (only if space remains)
    let badge = if ghost_mode {
        Some("GHOST".to_string())
    } else if opacity_pct < 100 {
        Some(format!("{opacity_pct}%"))
    } else {
        None
    };
    if let Some(label) = badge {
        let (lw, _) = text.measure(&label, 9.0, FontWeight::SemiBold, canvas.scale());
        let pill_w = lw + 10.0;
        let gap = if used_w > 0.0 { 8.0 } else { 0.0 };
        if used_w + gap + pill_w <= avail_w {
            let px = right_x - used_w - gap - pill_w;
            let py = 8.5;
            let ph = 15.0;
            canvas.fill_rounded_rect_alpha(px, py, pill_w, ph, 4.5, theme::SURFACE, 230);
            if ghost_mode {
                canvas.stroke_rounded_rect_alpha(px, py, pill_w, ph, 4.5, 1.0, theme::ACCENT, 210);
            } else {
                canvas.stroke_rounded_rect_alpha(px, py, pill_w, ph, 4.5, 1.0, theme::BORDER, 200);
            }
            text.draw_centered(
                canvas,
                &label,
                px + pill_w * 0.5,
                py + ph * 0.5,
                9.0,
                FontWeight::SemiBold,
                if ghost_mode {
                    theme::ACCENT
                } else {
                    theme::TEXT_DIM
                },
                255,
            );
        }
    }
}

fn draw_traffic_lights(canvas: &mut Canvas, pinned: bool, paused: bool, show_glyphs: bool) {
    // Red (hide to tray)
    canvas.fill_circle(RED_X, DOT_Y, DOT_R, theme::RED);
    canvas.stroke_circle_alpha(RED_X, DOT_Y, DOT_R - 0.3, 0.7, theme::RED_RIM, 180);

    // Yellow (pause / resume)
    canvas.fill_circle(YELLOW_X, DOT_Y, DOT_R, theme::YELLOW);
    canvas.stroke_circle_alpha(YELLOW_X, DOT_Y, DOT_R - 0.3, 0.7, theme::YELLOW_RIM, 180);

    // Green (always on top pin toggle)
    let green_fill = if pinned {
        theme::GREEN
    } else {
        theme::GREEN_UNPINNED
    };
    let green_rim = if pinned {
        theme::GREEN_RIM
    } else {
        theme::BORDER
    };
    canvas.fill_circle(GREEN_X, DOT_Y, DOT_R, green_fill);
    canvas.stroke_circle_alpha(GREEN_X, DOT_Y, DOT_R - 0.3, 0.7, green_rim, 200);

    if show_glyphs {
        let d = 2.4;
        canvas.draw_line_aa(
            RED_X - d,
            DOT_Y - d,
            RED_X + d,
            DOT_Y + d,
            1.35,
            theme::RED_GLYPH,
            230,
        );
        canvas.draw_line_aa(
            RED_X - d,
            DOT_Y + d,
            RED_X + d,
            DOT_Y - d,
            1.35,
            theme::RED_GLYPH,
            230,
        );

        if paused {
            canvas.draw_line_aa(
                YELLOW_X - 1.5,
                DOT_Y - 2.4,
                YELLOW_X + 2.2,
                DOT_Y,
                1.35,
                theme::YELLOW_GLYPH,
                230,
            );
            canvas.draw_line_aa(
                YELLOW_X - 1.5,
                DOT_Y + 2.4,
                YELLOW_X + 2.2,
                DOT_Y,
                1.35,
                theme::YELLOW_GLYPH,
                230,
            );
            canvas.draw_line_aa(
                YELLOW_X - 1.5,
                DOT_Y - 2.4,
                YELLOW_X - 1.5,
                DOT_Y + 2.4,
                1.35,
                theme::YELLOW_GLYPH,
                230,
            );
        } else {
            canvas.draw_line_aa(
                YELLOW_X - 2.7,
                DOT_Y,
                YELLOW_X + 2.7,
                DOT_Y,
                1.35,
                theme::YELLOW_GLYPH,
                230,
            );
        }

        let green_glyph = if pinned {
            theme::GREEN_GLYPH
        } else {
            theme::TEXT_DIM
        };
        canvas.draw_line_aa(
            GREEN_X - 2.6,
            DOT_Y,
            GREEN_X + 2.6,
            DOT_Y,
            1.35,
            green_glyph,
            230,
        );
        canvas.draw_line_aa(
            GREEN_X,
            DOT_Y - 2.6,
            GREEN_X,
            DOT_Y + 2.6,
            1.35,
            green_glyph,
            230,
        );
    }
}
