//! Whether a random picture is worth showing, and where to look at it
//! (docs/archive/projects/easier-start.md, section 6): a small render of it
//! measured -- how much of the frame it lights, how much shape it has --
//! and the view moved to hold it. A random flame is a speck, a formless
//! haze or half out of frame about as often as it is a picture.
//!
//! [`settle`] does both to one candidate; [`busiest`] finds where in an
//! escape-time picture there is something to go to.

use crate::config::FractalConfig;
use image::RgbaImage;

/// What a small render shows, by its light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    /// The share of the pixels that are lit.
    pub lit: f32,
    /// The spread of the brightness over the frame (its standard
    /// deviation, 0 to 0.5).
    pub contrast: f32,
    /// How much of the light is in shapes a few pixels wide, against the
    /// light there is: a haze has little, filaments much.
    pub detail: f32,
    /// The box that holds the light, less a little at each side, in the
    /// frame's widths from its centre: left, top, right, bottom.
    pub bounds: [f32; 4],
    /// The longest straight cut down a side of it, as a share of that
    /// side: a flame that ends in a line (`bipolar` fills a strip) has a
    /// long one, a flame that fades or curves none.
    pub cut: f32,
}

impl Look {
    /// Whether it is a picture: enough of it lit, in shapes rather than a
    /// haze or a scatter of dots, and no straight edge. The limits are
    /// from 300 flames of the shipped generators, looked at.
    pub fn is_a_picture(&self) -> bool {
        self.lit >= 0.15 && self.contrast >= 0.09 && (0.08..=0.7).contains(&self.detail) && self.cut < 0.5
    }

    /// The same of a random escape-time picture or solid, which has edges
    /// and flat parts by right: enough of it lit, and not all alike.
    pub fn shows_something(&self) -> bool {
        self.lit >= 0.15 && self.contrast >= 0.14
    }

    /// How near it is to one, for the best of several that are not.
    pub fn rank(&self) -> f32 {
        self.lit.min(0.4) + self.contrast.min(0.25) + self.detail.min(0.25) - self.cut.min(0.5)
    }
}

/// A pixel this bright counts as lit.
const LIT: f32 = 0.06;
/// The share of the light left out at each side of the bounds: a flame's
/// halo has no end.
const TAIL: f32 = 0.015;

fn luma(p: &image::Rgba<u8>) -> f32 {
    (0.2126 * p.0[0] as f32 + 0.7152 * p.0[1] as f32 + 0.0722 * p.0[2] as f32) / 255.0
}

/// `values` with each replaced by the mean of the 5 x 5 round it.
fn blurred(values: &[f32], w: usize, h: usize) -> Vec<f32> {
    let pass = |src: &[f32], step: usize, len: usize, at: &dyn Fn(usize) -> usize| {
        let mut out = vec![0.0; src.len()];
        for i in 0..src.len() {
            let p = at(i);
            let (mut sum, mut n) = (0.0, 0.0);
            for d in -2i64..=2 {
                let q = p as i64 + d;
                if q >= 0 && (q as usize) < len {
                    sum += src[(i as i64 + d * step as i64) as usize];
                    n += 1.0;
                }
            }
            out[i] = sum / n;
        }
        out
    };
    let across = pass(values, 1, w, &|i| i % w);
    pass(&across, w, h, &|i| i / w)
}

pub fn look(image: &RgbaImage) -> Look {
    let (w, h) = (image.width() as usize, image.height() as usize);
    if w == 0 || h == 0 {
        return Look::default();
    }
    let l: Vec<f32> = image.pixels().map(luma).collect();
    let n = l.len() as f32;
    let total: f32 = l.iter().sum();
    let mean = total / n;
    let contrast = (l.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n).sqrt();
    let smooth = blurred(&l, w, h);
    let detail = l.iter().zip(&smooth).map(|(a, b)| (a - b).abs()).sum::<f32>() / total.max(1e-3);

    let mut cols = vec![0.0f32; w];
    let mut rows = vec![0.0f32; h];
    for (i, v) in l.iter().enumerate() {
        let v = if *v > LIT { *v } else { 0.0 };
        cols[i % w] += v;
        rows[i / w] += v;
    }
    let ends = |line: &[f32]| -> (f32, f32) {
        let sum: f32 = line.iter().sum();
        if sum <= 0.0 {
            return (0.0, 0.0);
        }
        let edge = |it: &mut dyn Iterator<Item = (usize, &f32)>| {
            let mut so_far = 0.0;
            for (i, v) in it {
                so_far += v;
                if so_far >= sum * TAIL {
                    return i;
                }
            }
            0
        };
        let first = edge(&mut line.iter().enumerate());
        let last = edge(&mut line.iter().enumerate().rev());
        (first as f32 / line.len() as f32 - 0.5, (last + 1) as f32 / line.len() as f32 - 0.5)
    };
    let ((left, right), (top, bottom)) = (ends(&cols), ends(&rows));

    // A line of the frame a few pixels outside each end dark, and one as
    // far inside lit, over how much of the side.
    let lit_at = |x: i64, y: i64| x >= 0 && y >= 0 && x < w as i64 && y < h as i64 && l[y as usize * w + x as usize] > LIT;
    let px = |at: f32, len: usize| ((at + 0.5) * len as f32) as i64;
    let (x0, x1, y0, y1) = (px(left, w), px(right, w), px(top, h), px(bottom, h));
    let mut cut = 0.0f32;
    for shift in -4i64..=4 {
        let side = |vertical: bool, at: i64, out: i64, from: i64, to: i64| {
            let hits = (from..to)
                .filter(|&t| {
                    let p = |d: i64| if vertical { lit_at(at + d, t) } else { lit_at(t, at + d) };
                    p(-2 * out) && !p(2 * out) && !p(3 * out)
                })
                .count();
            hits as f32 / (to - from).max(1) as f32
        };
        let inside = |v: i64, len: usize| v > 3 && v < len as i64 - 4;
        for (vertical, at, out, len) in [(true, x0, -1, w), (true, x1, 1, w), (false, y0, -1, h), (false, y1, 1, h)] {
            if inside(at + shift, len) {
                let (from, to) = if vertical { (y0, y1) } else { (x0, x1) };
                cut = cut.max(side(vertical, at + shift, out, from, to));
            }
        }
    }
    Look { cut, lit: l.iter().filter(|v| **v > LIT).count() as f32 / n, contrast, detail, bounds: [left, top, right, bottom] }
}

/// `config`'s flame view moved to fill `fill` of the frame with what
/// `look` found, on the square render it was measured from.
pub fn frame(config: &mut FractalConfig, look: &Look, fill: f32) {
    let [left, top, right, bottom] = look.bounds;
    let size = (right - left).max(bottom - top);
    if size <= 0.0 {
        return;
    }
    // A square of side 1 is 4 / zoom world units (`gesture::flame_pan`).
    let span = 4.0 / config.zoom;
    let (dx, dy) = config.screen_delta_to_pan_frame(((left + right) * 0.5 * span) as f64, ((top + bottom) * 0.5 * span) as f64);
    config.pan_x += dx;
    config.pan_y += dy;
    config.zoom = (config.zoom * fill / size).clamp(0.05, 20.0);
}

/// What to do with a candidate's view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// Moved to fill the frame: a new flame, whose own view is a guess.
    Frame,
    /// Kept, unless what is there is no picture: a change to a flame the
    /// user has framed.
    Keep,
}

/// How much of the frame a framed flame fills.
const FILL: f32 = 0.85;

/// `config` looked at, its view moved as `view` says, and how it looks
/// there: one or two small renders.
pub async fn settle(device: &wgpu::Device, queue: &wgpu::Queue, mut config: FractalConfig, view: View) -> (FractalConfig, Look) {
    use crate::renderer::render_preview_async;
    if view == View::Keep {
        let at = look(&render_preview_async(device, queue, &config).await);
        // The camera frames a 3D flame, and this moves a 2D view.
        if at.is_a_picture() || config.render_mode != crate::scene::transforms::RenderMode::TwoD {
            return (config, at);
        }
        // From where a flame usually is: the view may be deep in one that
        // is not there any more.
        (config.pan_x, config.pan_y, config.zoom) = (0.0, 0.0, 1.0);
    }
    if config.render_mode == crate::scene::transforms::RenderMode::TwoD {
        config.zoom *= 0.5;
        let wide = look(&render_preview_async(device, queue, &config).await);
        frame(&mut config, &wide, FILL);
    }
    let at = look(&render_preview_async(device, queue, &config).await);
    (config, at)
}

/// The places in `image` with the most going on, the best first, in the
/// frame's widths from its centre: up to `n`, apart from one another,
/// the middle preferred to the edges.
pub fn busiest(image: &RgbaImage, n: usize) -> Vec<[f32; 2]> {
    const CELL: usize = 16;
    let (w, h) = (image.width() as usize, image.height() as usize);
    let l: Vec<f32> = image.pixels().map(luma).collect();
    if w < 4 * CELL || h < 4 * CELL {
        return Vec::new();
    }
    let smooth = blurred(&l, w, h);
    let mut cells = Vec::new();
    for cy in 1..h / CELL - 1 {
        for cx in 1..w / CELL - 1 {
            // The cell's detail, and where in it the detail is.
            let (mut sum, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32);
            for y in cy * CELL..(cy + 1) * CELL {
                for x in cx * CELL..(cx + 1) * CELL {
                    let d = (l[y * w + x] - smooth[y * w + x]).abs();
                    sum += d;
                    sx += d * (x as f32 + 0.5);
                    sy += d * (y as f32 + 0.5);
                }
            }
            if sum > 0.0 {
                let at = [sx / sum / w as f32 - 0.5, sy / sum / h as f32 - 0.5];
                cells.push((sum * (1.0 - at[0].hypot(at[1])), at));
            }
        }
    }
    cells.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<[f32; 2]> = Vec::new();
    for (_, at) in cells {
        if out.len() == n {
            break;
        }
        if out.iter().all(|o| (o[0] - at[0]).hypot(o[1] - at[1]) > 0.15) {
            out.push(at);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(f: impl Fn(f32, f32) -> f32) -> RgbaImage {
        RgbaImage::from_fn(128, 128, |x, y| {
            let v = (f((x as f32 + 0.5) / 128.0 - 0.5, (y as f32 + 0.5) / 128.0 - 0.5).clamp(0.0, 1.0) * 255.0) as u8;
            image::Rgba([v, v, v, 255])
        })
    }

    /// Rings are a picture; a haze, a few dots and a strip that ends in a
    /// line are not.
    #[test]
    fn a_haze_a_speck_and_a_strip_are_no_pictures() {
        let r = |x: f32, y: f32| x.hypot(y);
        let rings = look(&picture(|x, y| if r(x, y) < 0.42 { 0.5 + 0.5 * (r(x, y) * 90.0).sin() } else { 0.0 }));
        assert!(rings.is_a_picture(), "{rings:?}");
        let haze = look(&picture(|x, y| 0.8 - 1.8 * r(x, y)));
        assert!(!haze.is_a_picture(), "{haze:?}");
        let speck = look(&picture(|x, y| if r(x, y) < 0.03 { 1.0 } else { 0.0 }));
        assert!(!speck.is_a_picture(), "{speck:?}");
        let strip = look(&picture(|x, y| if x.abs() < 0.4 { 0.5 + 0.5 * (r(x, y) * 90.0).sin() } else { 0.0 }));
        assert!(!strip.is_a_picture() && strip.cut > 0.5, "{strip:?}");
        assert!(rings.rank() > haze.rank() && rings.rank() > speck.rank());
        assert_eq!(look(&RgbaImage::new(64, 64)).lit, 0.0);
    }

    /// The view goes to the light, and holds it: what was a small disc off
    /// the centre fills the share asked for, in the middle.
    #[test]
    fn the_view_is_moved_to_hold_the_flame() {
        let mut c = FractalConfig::default();
        (c.pan_x, c.pan_y, c.zoom, c.rotation) = (0.3, -0.2, 0.5, 0.4);
        let (cx, cy, radius) = (0.2f32, -0.1f32, 0.1f32);
        let seen = look(&picture(|x, y| if (x - cx).hypot(y - cy) < radius { 1.0 } else { 0.0 }));
        // Where the disc's centre is in the world, before and after.
        let world = |c: &FractalConfig, x: f32, y: f32| {
            let (dx, dy) = c.screen_delta_to_pan_frame((x * 4.0 / c.zoom) as f64, (y * 4.0 / c.zoom) as f64);
            (c.pan_x + dx, c.pan_y + dy)
        };
        let before = world(&c, cx, cy);
        let zoom = c.zoom;
        frame(&mut c, &seen, 0.8);
        assert!((c.pan_x - before.0).abs() < 0.05 && (c.pan_y - before.1).abs() < 0.05, "{before:?} {} {}", c.pan_x, c.pan_y);
        // 0.2 of the frame before, 0.8 of it after (less the tail).
        assert!((c.zoom / zoom / 4.0 - 1.0).abs() < 0.2, "{}", c.zoom);
    }

    /// The busy corner is found, not the flat rest.
    #[test]
    fn the_busiest_place_is_where_the_detail_is() {
        let image = picture(|x, y| if (0.1..0.3).contains(&x) && (-0.3..-0.1).contains(&y) { 0.5 + 0.5 * (x * 400.0).sin() } else { 0.4 });
        let at = busiest(&image, 3)[0];
        assert!((0.08..0.32).contains(&at[0]) && (-0.32..-0.08).contains(&at[1]), "{at:?}");
    }
}

#[cfg(all(test, not(target_arch = "wasm32"), feature = "terrain"))]
mod inspection {
    use super::*;

    /// Random flames of the shipped generators, framed and measured, into
    /// `output/start/`: `SEEDS=1-24 SCRIPTS=basic_random,mandala`.
    #[test]
    #[ignore = "inspection; needs a GPU"]
    fn screen_random_flames() {
        let (device, queue) = crate::escape::terrain::gpu_tests::device().expect("gpu");
        let dir = std::path::Path::new("output/start");
        std::fs::create_dir_all(dir).unwrap();
        let scripts = std::env::var("SCRIPTS").unwrap_or_else(|_| "basic_random,grand_julian,gnarls,mandala".into());
        let seeds = std::env::var("SEEDS").unwrap_or_else(|_| "1-24".into());
        let (a, b) = seeds.split_once('-').expect("SEEDS=from-to");
        for id in scripts.split(',') {
            for seed in a.parse::<u64>().unwrap()..=b.parse::<u64>().unwrap() {
                let c = crate::scene::start_flames::generated(id, seed).expect("runs");
                let t = std::time::Instant::now();
                let (c, l) = pollster::block_on(settle(&device, &queue, c, View::Frame));
                let ms = t.elapsed().as_millis();
                println!("LOOK {id} {seed} {:.3} {:.3} {:.3} {:.2} {} view {} {} {} {ms} ms", l.lit, l.contrast, l.detail, l.cut, l.is_a_picture(), c.pan_x, c.pan_y, c.zoom);
                crate::renderer::render_preview(&device, &queue, &c).save(dir.join(format!("{id}-{seed}.png"))).unwrap();
            }
        }
    }
}
