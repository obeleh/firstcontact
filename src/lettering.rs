//! Signwriter's lettering for shop fascias (#814).
//!
//! Shop names are drawn from the Hershey vector fonts (see
//! `assets/CREDITS.md`): each glyph is a set of pen strokes, stroked here as
//! thick antialiased lines onto a painted board with a pinstripe border and a
//! soft shadow under the letters. Street-name plates and posters keep the
//! pixel font in `sign.rs`.

use crate::sim::maps::SignStyle;
use std::sync::OnceLock;

/// One glyph: its advance bounds and pen strokes, in font units with `y`
/// growing downwards and the baseline at `y = 9`.
struct Glyph {
    left: f32,
    right: f32,
    strokes: Vec<Vec<(f32, f32)>>,
}

/// Font units from the top of a capital to the baseline.
const CAP_TOP: f32 = -12.;
const BASELINE: f32 = 9.;

fn parse(jhf: &str) -> Vec<Glyph> {
    jhf.lines()
        .filter(|line| line.len() >= 10)
        .map(|line| {
            let data = line.as_bytes();
            let coord = |b: u8| f32::from(b) - f32::from(b'R');
            let mut strokes = vec![Vec::new()];
            for pair in data[10..].as_chunks::<2>().0 {
                if pair == b" R" {
                    strokes.push(Vec::new());
                } else {
                    strokes
                        .last_mut()
                        .unwrap()
                        .push((coord(pair[0]), coord(pair[1])));
                }
            }
            strokes.retain(|s| !s.is_empty());
            Glyph {
                left: coord(data[8]),
                right: coord(data[9]),
                strokes,
            }
        })
        .collect()
}

/// The glyphs for ASCII 32 upwards in `style`'s face.
fn font(style: SignStyle) -> &'static [Glyph] {
    static SERIF: OnceLock<Vec<Glyph>> = OnceLock::new();
    static SANS: OnceLock<Vec<Glyph>> = OnceLock::new();
    static SCRIPT: OnceLock<Vec<Glyph>> = OnceLock::new();
    match style {
        // Times Roman Bold: the shaded serif of painted shop boards.
        SignStyle::Serif => SERIF.get_or_init(|| parse(include_str!("fonts/timesrb.jhf"))),
        // Futura Light, stroked heavy: a clean workshop sans.
        SignStyle::Sans => SANS.get_or_init(|| parse(include_str!("fonts/futural.jhf"))),
        // Complex Script: a signwriter's flowing hand.
        SignStyle::Script => SCRIPT.get_or_init(|| parse(include_str!("fonts/scriptc.jhf"))),
    }
}

fn glyph(style: SignStyle, c: char) -> Option<&'static Glyph> {
    let i = (c as usize).checked_sub(32)?;
    font(style).get(i)
}

/// Pen width in font units: Futura is a single stroke and wants weight; the
/// serif and script faces are already drawn with several strokes per stem.
fn pen(style: SignStyle) -> f32 {
    match style {
        SignStyle::Serif => 1.5,
        SignStyle::Sans => 2.9,
        SignStyle::Script => 1.7,
    }
}

/// What the board says in `style`: script is written in title case ("Luigi's
/// Pizza", "Loaf at First Sight"); the map's text stays upper case so every
/// client can read it.
pub(super) fn display_text(style: SignStyle, text: &str) -> String {
    if style != SignStyle::Script {
        return text.to_owned();
    }
    const SMALL: [&str; 8] = ["A", "AN", "AND", "AT", "BY", "OF", "ON", "THE"];
    text.split(' ')
        .enumerate()
        .map(|(i, word)| {
            let lower = word.to_ascii_lowercase();
            if i > 0 && SMALL.contains(&word) {
                return lower;
            }
            let mut chars = lower.chars();
            chars
                .next()
                .map(|c| c.to_ascii_uppercase().to_string() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn line_width(style: SignStyle, line: &str) -> f32 {
    line.chars()
        .filter_map(|c| glyph(style, c))
        .map(|g| g.right - g.left)
        .sum()
}

/// The board as `w` by `h` sRGBA texels, row by row from the top: `text` in
/// `ink` on `paper`, `aspect` times as wide as it is tall.
pub(super) fn board(
    style: SignStyle,
    text: &str,
    aspect: f32,
    paper: u32,
    ink: u32,
) -> (u32, u32, Vec<u8>) {
    let text = display_text(style, text);
    // Narrow boards stack their words; fascias keep one line.
    let lines: Vec<&str> = if aspect < 1.5 {
        text.split_whitespace().collect()
    } else {
        vec![text.as_str()]
    };
    let h = (2048. / aspect).clamp(48., 192.).round() as u32 * lines.len().max(1) as u32;
    let h = h.min(512);
    let w = ((h as f32 * aspect).round() as u32).clamp(16, 2048);
    let (wf, hf) = (w as f32, h as f32);

    // Font units to texels: capitals fill 58 % of a line's height, unless the
    // widest line must shrink to leave a margin inside the border.
    let line_h = hf / lines.len().max(1) as f32;
    let widest = lines
        .iter()
        .map(|l| line_width(style, l))
        .fold(1f32, f32::max);
    // Script capitals stand a little smaller and higher, leaving room for
    // its long descenders above the pinstripe.
    let (cap, lift) = if style == SignStyle::Script {
        (0.42, 0.15)
    } else {
        (0.58, 0.)
    };
    let scale = (cap * line_h / (BASELINE - CAP_TOP)).min(0.82 * wf / widest);
    let radius = (0.5 * pen(style) * scale).max(0.7);

    let mut cover = vec![0f32; (w * h) as usize];
    for (row, line) in lines.iter().enumerate() {
        let mut x = (wf - line_width(style, line) * scale) / 2.;
        // Centre the capitals' height in the line.
        let mid = line_h * (row as f32 + 0.5 - lift);
        let y0 = mid - (CAP_TOP + BASELINE) / 2. * scale;
        for c in line.chars() {
            let Some(g) = glyph(style, c) else { continue };
            let ox = x - g.left * scale;
            for stroke in &g.strokes {
                let pts: Vec<_> = stroke
                    .iter()
                    .map(|&(px, py)| (ox + px * scale, y0 + py * scale))
                    .collect();
                if pts.len() == 1 {
                    stamp(&mut cover, w, h, pts[0], pts[0], radius);
                }
                for seg in pts.windows(2) {
                    stamp(&mut cover, w, h, seg[0], seg[1], radius);
                }
            }
            x += (g.right - g.left) * scale;
        }
    }

    let rgb = |c: u32| {
        [
            (c >> 16 & 0xff) as f32,
            (c >> 8 & 0xff) as f32,
            (c & 0xff) as f32,
        ]
    };
    let (paper, ink) = (rgb(paper), rgb(ink));
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * t);
    let stripe = mix(paper, ink, 0.7);
    // The shadow falls down and right by a fraction of a stroke.
    let off = (radius * 0.9).max(1.).round() as i64;
    let inset = (hf.min(wf) * 0.07).round();
    let thick = (hf.min(wf) * 0.025).max(1.);
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // A painted board: a touch lighter at the top, darker at the foot.
            let t = fy / hf;
            let mut c = paper.map(|v| v * (1.06 - 0.14 * t));
            // A pinstripe inset from the edge.
            let edge = fx.min(wf - fx).min(fy).min(hf - fy);
            if (edge - inset).abs() < thick / 2. {
                c = stripe;
            }
            let sx = x as i64 - off;
            let sy = y as i64 - off;
            if sx >= 0 && sy >= 0 {
                let s = cover[(sy as u32 * w + sx as u32) as usize];
                c = c.map(|v| v * (1. - 0.45 * s));
            }
            let k = cover[(y * w + x) as usize];
            if k > 0. {
                // Letters catch a little light along their tops.
                let lit = ink.map(|v| (v * 1.1).min(255.));
                c = mix(c, mix(lit, ink, t), k);
            }
            data.extend(c.map(|v| v.round().clamp(0., 255.) as u8));
            data.push(0xff);
        }
    }
    (w, h, data)
}

/// Strokes the segment `a`–`b` with a round pen of `radius` texels into
/// `cover`, antialiased over one texel.
fn stamp(cover: &mut [f32], w: u32, h: u32, a: (f32, f32), b: (f32, f32), radius: f32) {
    let r = radius + 1.;
    let x0 = (a.0.min(b.0) - r).floor().max(0.) as u32;
    let x1 = ((a.0.max(b.0) + r).ceil() as u32).min(w);
    let y0 = (a.1.min(b.1) - r).floor().max(0.) as u32;
    let y1 = ((a.1.max(b.1) + r).ceil() as u32).min(h);
    let (vx, vy) = (b.0 - a.0, b.1 - a.1);
    let vv = (vx * vx + vy * vy).max(1e-6);
    for y in y0..y1 {
        for x in x0..x1 {
            let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
            let t = ((px * vx + py * vy) / vv).clamp(0., 1.);
            let d = ((px - vx * t).powi(2) + (py - vy * t).powi(2)).sqrt();
            let k = (radius + 0.5 - d).clamp(0., 1.);
            let cell = &mut cover[(y * w + x) as usize];
            *cell = cell.max(k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: [SignStyle; 3] = [SignStyle::Serif, SignStyle::Sans, SignStyle::Script];

    #[test]
    fn every_sign_character_has_strokes_in_every_face() {
        for style in STYLES {
            for c in ('A'..='Z')
                .chain('a'..='z')
                .chain('0'..='9')
                .chain(['&', '\''])
            {
                let g = glyph(style, c).unwrap_or_else(|| panic!("{style:?} {c}"));
                assert!(!g.strokes.is_empty() && g.right > g.left, "{style:?} {c}");
            }
            assert!(glyph(style, ' ').unwrap().strokes.is_empty());
        }
    }

    #[test]
    fn script_signs_read_in_title_case() {
        assert_eq!(
            display_text(SignStyle::Script, "LUIGI'S PIZZA"),
            "Luigi's Pizza"
        );
        assert_eq!(
            display_text(SignStyle::Script, "LOAF AT FIRST SIGHT"),
            "Loaf at First Sight"
        );
        assert_eq!(
            display_text(SignStyle::Serif, "FIRE STATION"),
            "FIRE STATION"
        );
    }

    /// The letters sit inside the pinstripe, centred, in the ink colour,
    /// with the board's paint round them.
    #[test]
    fn a_fascia_letters_its_name_inside_the_border() {
        for style in STYLES {
            let (w, h, data) = board(style, "FIRE STATION", 9., 0x8a1c14, 0xf2ede2);
            let inked = |x: u32, y: u32| {
                let i = ((y * w + x) * 4) as usize;
                data[i] > 0xc0 && data[i + 1] > 0xc0
            };
            let cols: Vec<u32> = (0..w).filter(|&x| (0..h).any(|y| inked(x, y))).collect();
            let rows: Vec<u32> = (0..h).filter(|&y| (0..w).any(|x| inked(x, y))).collect();
            assert!(!cols.is_empty(), "{style:?} drew nothing");
            let (left, right) = (cols[0], w - 1 - cols[cols.len() - 1]);
            let (top, bottom) = (rows[0], h - 1 - rows[rows.len() - 1]);
            // Clear of the stripe, which only tints the paint toward the ink.
            assert!(
                left > w / 20 && right > w / 20,
                "{style:?} {left} {right} of {w}"
            );
            assert!(
                left.abs_diff(right) < w / 25,
                "{style:?} off centre: {left} {right}"
            );
            assert!(
                top > h / 10 && bottom > h / 20,
                "{style:?} {top} {bottom} of {h}"
            );
            // Letters fill a good part of the height.
            assert!(h - top - bottom > h * 2 / 5, "{style:?} letters too small");
        }
    }

    /// A script fascia's descenders (the f and g of "Loaf at First Sight")
    /// end above the pinstripe rather than running through it.
    #[test]
    fn script_descenders_clear_the_pinstripe() {
        let (w, h, data) = board(
            SignStyle::Script,
            "LOAF AT FIRST SIGHT",
            13.5,
            0x5a2018,
            0xf0dcae,
        );
        let inked = |x: u32, y: u32| {
            let i = ((y * w + x) * 4) as usize;
            data[i] > 0xc0 && data[i + 1] > 0xa0
        };
        // The stripe tints whole rows and the board's ends; letters ink only
        // part of a row between them.
        let inner = w / 10..w * 9 / 10;
        let lowest = (0..h)
            .rev()
            .find(|&y| {
                (1..w / 2).contains(&(inner.clone().filter(|&x| inked(x, y)).count() as u32))
            })
            .unwrap();
        let inset = (h.min(w) as f32 * 0.07).round() as u32;
        assert!(h - 1 - lowest > inset + h / 25, "{lowest} of {h}");
    }

    #[test]
    fn stamping_antialiases_a_thick_line() {
        let (w, h) = (20, 10);
        let mut cover = vec![0.; 200];
        stamp(&mut cover, w, h, (2., 5.), (18., 5.), 2.);
        assert_eq!(cover[5 * 20 + 10], 1.);
        assert_eq!(cover[0], 0.);
        assert!(cover.iter().any(|&k| k > 0. && k < 1.), "no soft edge");
    }
}
