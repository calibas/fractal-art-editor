//! A solid flame's surface, for the high-resolution exporter: found before
//! anything is plotted, by the app's own rule (solid_surface.wgsl,
//! `renderer::solid_surface`) from samples of its own.
//!
//! The exporter's histogram is one sum for the whole export, so a picture
//! gathered behind a surface still settling could not be put right after.
//! And the counts a surface is found by are more than twice the histogram:
//! searched first, they are freed before it is made.

use wgpu::*;

use super::accumulate::AccumulateParams;
use crate::gpu::buffers::FlameBuffers;
use crate::renderer::solid_surface::{SurfaceCells, SurfacePass, SurfaceView};

/// The search's share of an export's dispatches, on top of them, where that
/// is evidence enough; as many as the export's own where it is not. And the
/// fewest: enough to close the ranges.
const SHARE: u64 = 4;
const FEWEST: u64 = 8;

/// The samples a cell is to be due, of the amount that makes a surface, in
/// the search's last epoch. With fewer, whether a faint sheet is a surface
/// is chance, a pixel at a time, and it renders as glass: the search takes
/// longer, and tiles of cells find it (`solid_surface.wgsl`).
const EVIDENCE: f64 = 2.0;

/// And past this many it needs no more: a long export's search is shorter.
const PLENTY: f64 = 64.0;

/// The most the cells may take. Past it a cell is 2x2 pixels, or more.
const BUDGET: u64 = 1_600 * 1024 * 1024;

const SLICES: u32 = FlameBuffers::SURFACE_SLICES;
const TEXELS: u32 = FlameBuffers::SHADOW_MAP_RES * FlameBuffers::SHADOW_MAP_RES;

pub struct SurfaceSearch {
    cells: Buffer,
    params: Buffer,
    pipeline: ComputePipeline,
    bind_group: BindGroup,
    standing: Buffer,
    pass: SurfacePass,
    /// Pixels to a cell's side, and the grid of cells.
    cell: u32,
    grid: (u32, u32),
    /// Whether tiles of cells search too.
    tiled: bool,
    /// The casting lights' slots.
    casting: Vec<u32>,
    dispatches: u64,
    /// The dispatches counted when the surface was last found.
    found_at: u64,
}

/// `surface_decode` (surface_sample.wgsl): a surface's depth, and its
/// opacity.
pub fn decode(word: u32) -> (f32, f32) {
    let ord = !word;
    let bits = if ord & 0x8000_0000 != 0 { ord ^ 0x8000_0000 } else { !ord };
    (f32::from_bits(bits), (bits & 15) as f32 / 15.0)
}

/// A surface at `depth`, `opacity` fifteenths opaque.
fn encode(depth: f32, opacity: u32) -> u32 {
    let ord = |bits: u32| if bits & 0x8000_0000 != 0 { !bits } else { bits | 0x8000_0000 };
    !ord((depth.to_bits() & !15) | opacity)
}

/// The dispatches a search takes of an export of `dispatches`, and the
/// samples a pixel is due in its last epoch: `due`, the amount that makes a
/// surface, in the export's own samples a pixel.
fn plan(dispatches: u64, due: f64) -> (u64, f64) {
    let least = (dispatches / SHARE).max(FEWEST);
    let half = |searches: u64| due * searches as f64 / dispatches.max(1) as f64 * 0.5;
    let wanted = (least as f64 * EVIDENCE / half(least).max(1e-12)).ceil();
    let plenty = (least as f64 * PLENTY / half(least).max(1e-12)).ceil() as u64;
    let searches = (wanted as u64).clamp(least, dispatches.max(least)).min(plenty.max(2 * FEWEST)).max(FEWEST);
    (searches, half(searches))
}

/// Give each cell alone at its depth, among neighbours that agree on
/// another (five at least; the rest may be strays of their own), theirs: a
/// stray sample's, or one that never met its surface. (A
/// point of the flame in front of them is plotted still: what is nearer
/// than the surface always is.)
fn mend(words: &[u32], width: usize, shell: f32) -> Vec<u32> {
    use rayon::prelude::*;
    let height = words.len() / width.max(1);
    let mut out = words.to_vec();
    out.par_chunks_mut(width).enumerate().for_each(|(y, row)| {
        for (x, word) in row.iter_mut().enumerate() {
            if *word == 0 {
                continue;
            }
            let own = decode(*word).0;
            let (mut like, mut others, mut around) = (0, 0, [(0.0f32, 0u32); 8]);
            for ny in y.saturating_sub(1)..(y + 2).min(height) {
                for nx in x.saturating_sub(1)..(x + 2).min(width) {
                    let other = words[ny * width + nx];
                    if other == 0 || (nx, ny) == (x, y) {
                        continue;
                    }
                    let d = decode(other).0;
                    if (d - own).abs() <= 2.0 * shell {
                        like += 1;
                        continue;
                    }
                    around[others] = (d, (decode(other).1 * 15.0).round() as u32);
                    others += 1;
                }
            }
            if others < 5 || like > 1 {
                continue;
            }
            let around = &mut around[..others];
            around.sort_by(|a, b| a.0.total_cmp(&b.0));
            let middle = around[others / 2].0;
            let agreed = around.iter().filter(|(d, _)| (d - middle).abs() < 0.25 * (middle - own).abs());
            let (n, sum, opaque) = agreed.fold((0, 0.0f32, 0), |(n, sum, most), &(d, o)| (n + 1, sum + d, o.max(most)));
            if n >= 5 {
                *word = encode(sum / n as f32, opaque);
            }
        }
    });
    out
}

/// How an image's surface is searched for.
#[derive(Debug, PartialEq)]
struct Cells {
    /// Pixels to a cell's side, and the grid of them.
    cell: u32,
    grid: (u32, u32),
    /// Whether tiles of them search too.
    tiled: bool,
    bytes: u64,
}

/// The finest cells that, with `lights` maps', fit `room` bytes, where a
/// pixel is due `due`: with tiles where a cell's own samples are too few
/// (`SurfacePass::wants_tiles`), and the largest of those have enough.
fn cell_for(width: u32, height: u32, lights: u32, room: u64, due: f64) -> Cells {
    let mut cell = SurfacePass::cell_for_tiles(due).clamp(1, 16);
    loop {
        let grid = (width.div_ceil(cell), height.div_ceil(cell));
        let tiled = SurfacePass::wants_tiles(due * (cell * cell) as f64);
        let all = grid.0 as u64 * grid.1 as u64 + lights as u64 * TEXELS as u64;
        let bytes = (all * (SLICES as u64 + 3) + if tiled { FlameBuffers::tile_words(grid.0, grid.1) as u64 } else { 0 }) * 4;
        if bytes <= room || cell >= 64 {
            return Cells { cell, grid, tiled, bytes };
        }
        cell += 1;
    }
}

impl SurfaceSearch {
    /// `dispatches` and `samples` are the export's own; `scale` its pixels
    /// to a unit of the world, `density` the flame's `surface_density`.
    /// `layout` and `spare` are the scatter's bind group layout and its
    /// stand-in for the shadow maps.
    pub fn new(device: &Device, layout: &BindGroupLayout, sample_buffer: &Buffer, spare: &Buffer, (width, height): (u32, u32), shadow_dirs: &[[f32; 4]; 4], (dispatches, samples): (u64, u64), scale: f64, density: f32) -> Self {
        let casting: Vec<u32> = (0..4u32).filter(|&i| shadow_dirs[i as usize][3] > 0.0).collect();
        let (dispatches, due) = plan(dispatches, density as f64 * samples as f64 / (scale * scale));
        let limits = device.limits();
        let room = BUDGET.min(limits.max_storage_buffer_binding_size as u64).min(limits.max_buffer_size);
        let Cells { cell, grid, tiled, bytes } = cell_for(width, height, casting.len() as u32, room, due);
        log::info!("High-res export: finding the surface by {dispatches} dispatches in {}x{} cells of {cell} pixel(s){}, {} MB", grid.0, grid.1, if tiled { " and tiles of them" } else { "" }, bytes / (1024 * 1024));
        // Zeroed as made: no cell has a range.
        let cells = device.create_buffer(&BufferDescriptor {
            label: Some("Export Surface Cells"),
            size: bytes,
            usage: BufferUsages::STORAGE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let params = device.create_buffer(&BufferDescriptor {
            label: Some("Export Surface Params"),
            size: std::mem::size_of::<AccumulateParams>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let standing = device.create_buffer(&BufferDescriptor {
            label: Some("Export Surface Stand-in"),
            size: 16,
            usage: BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("Export Surface Bind Group"),
            layout,
            entries: &[
                BindGroupEntry { binding: 0, resource: sample_buffer.as_entire_binding() },
                BindGroupEntry { binding: 1, resource: params.as_entire_binding() },
                BindGroupEntry { binding: 2, resource: cells.as_entire_binding() },
                BindGroupEntry { binding: 3, resource: spare.as_entire_binding() },
            ],
        });
        Self {
            pipeline: super::accumulate::create_find_pipeline(device, layout),
            pass: SurfacePass::new(device),
            cells, params, bind_group, standing, cell, grid, tiled, casting, dispatches,
            found_at: 0,
        }
    }

    /// The dispatches it takes.
    pub fn dispatches(&self) -> u64 {
        self.dispatches
    }

    /// Pixels to a cell's side.
    pub fn cell(&self) -> u32 {
        self.cell
    }

    fn pixels(&self) -> u32 {
        self.grid.0 * self.grid.1
    }

    fn tile_offset(&self) -> u32 {
        self.pixels() + self.casting.len() as u32 * TEXELS
    }

    fn aux_offset(&self) -> u32 {
        self.tile_offset() + if self.tiled { FlameBuffers::tile_words(self.grid.0, self.grid.1) } else { 0 }
    }

    /// Count one dispatch's samples, `plotted` of them, the search's
    /// `dispatch`th; and find the surfaces where an epoch ends: at every
    /// dispatch while the ranges close, then each a third as long as all
    /// before it, so that a cell that first met the far side of a ball has
    /// the finds to cross it; and the last is half the search. Where tiles
    /// search, an epoch is as long as they need (`SurfacePass::due`), and
    /// the last a third of the search at the least -- a fifth, after one
    /// that made the tiles smaller, as at an edge those begin wrong.
    pub fn count(&mut self, device: &Device, queue: &Queue, mut params: AccumulateParams, plotted: u64, dispatch: u64, scale: f64, view: SurfaceView) {
        params.bound_width = self.grid.0;
        params.bound_height = self.grid.1;
        params.slices = SLICES;
        params.cell = self.cell;
        params.maps_offset = self.pixels();
        params.aux_offset = self.aux_offset();
        params.tiles = if self.tiled { self.pass.tiles() } else { 0 };
        params.tile_offset = self.tile_offset();
        params.shadow_count = if self.casting.is_empty() { 0 } else { 4 };
        for d in &mut params.shadow_dirs {
            d[3] = 0.0;
        }
        for (place, &slot) in self.casting.iter().enumerate() {
            params.shadow_dirs[slot as usize][3] = 2.0 + place as f32;
        }
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
        let mut encoder = device.create_command_encoder(&CommandEncoderDescriptor { label: Some("Export Surface Search") });
        {
            let mut pass = encoder.begin_compute_pass(&ComputePassDescriptor { label: Some("Export Surface Count"), timestamp_writes: None });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.dispatch_workgroups(super::accumulate::accumulate_dispatch_groups(params.sample_count), 1, 1);
        }
        self.pass.counted(plotted);
        let done = dispatch + 1;
        let half = self.dispatches / 2;
        let cell_scale = scale / self.cell as f64;
        let ends = done == self.dispatches || if self.tiled {
            let room = 3 * done <= 2 * self.dispatches || (self.pass.tiles_are_new() && 5 * done <= 4 * self.dispatches);
            room && self.pass.due(view.density as f64 / (cell_scale * cell_scale))
        } else {
            done == half || (done < half && (done < FEWEST || done >= self.found_at + self.found_at.div_ceil(3)))
        };
        if ends {
            self.found_at = done;
            let mut maps = [None; 4];
            for (place, m) in maps.iter_mut().enumerate().take(self.casting.len()) {
                *m = Some(self.pixels() + place as u32 * TEXELS);
            }
            let cells = SurfaceCells {
                buffer: &self.cells,
                standing: &self.standing,
                grid: self.grid,
                scale: cell_scale,
                depth_offset: 0,
                aux_offset: self.aux_offset(),
                tile_offset: self.tiled.then(|| self.tile_offset()),
                maps,
            };
            self.pass.run(device, queue, &mut encoder, cells, view, 0);
        }
        queue.submit(std::iter::once(encoder.finish()));
    }

    /// The bytes of the pixel cells' surfaces in `cells`.
    pub fn found(&self) -> (&Buffer, u64) {
        (&self.cells, self.pixels() as u64 * 4)
    }

    /// The pixel cells' surfaces, `cells`' first words read back, a word to
    /// each of the image's `width` x `height` pixels: between the cells'
    /// middles where they lie on one surface (within `shell`), so that
    /// a slope has no steps.
    pub fn spread(&self, words: &[u32], width: u32, height: u32, shell: f32) -> Vec<u32> {
        let words = &mend(words, self.grid.0 as usize, shell);
        if self.cell == 1 {
            return words.to_vec();
        }
        use rayon::prelude::*;
        let (gw, gh, cell) = (self.grid.0, self.grid.1, self.cell);
        // The cell before a pixel and how far on it is to the next.
        let between = |v: u32, n: u32| {
            let at = ((v as f32 + 0.5) / cell as f32 - 0.5).max(0.0);
            let i = (at as u32).min(n - 1);
            (i, (i + 1).min(n - 1), at - i as f32)
        };
        let mut out = vec![0u32; width as usize * height as usize];
        out.par_chunks_mut(width as usize).enumerate().for_each(|(y, row)| {
            let (y0, y1, fy) = between(y as u32, gh);
            for (x, word) in row.iter_mut().enumerate() {
                let own = words[((y as u32 / cell) * gw + x as u32 / cell) as usize];
                *word = own;
                if own == 0 {
                    continue;
                }
                let (x0, x1, fx) = between(x as u32, gw);
                let (near, opacity) = decode(own);
                let (mut sum, mut weight) = (0.0f32, 0.0f32);
                for (cx, cy, w) in [(x0, y0, (1.0 - fx) * (1.0 - fy)), (x1, y0, fx * (1.0 - fy)), (x0, y1, (1.0 - fx) * fy), (x1, y1, fx * fy)] {
                    let other = words[(cy * gw + cx) as usize];
                    let (d, _) = decode(other);
                    if other != 0 && (d - near).abs() <= shell * 2.0 {
                        sum += w * d;
                        weight += w;
                    }
                }
                if weight > 0.0 {
                    *word = encode(sum / weight, (opacity * 15.0).round() as u32);
                }
            }
        });
        out
    }

    /// Copy the maps' surfaces to their lights' slots in `maps`.
    pub fn copy_maps(&self, encoder: &mut CommandEncoder, maps: &Buffer) {
        for (place, &slot) in self.casting.iter().enumerate() {
            let from = (self.pixels() as u64 + place as u64 * TEXELS as u64) * 4;
            encoder.copy_buffer_to_buffer(&self.cells, from, maps, slot as u64 * TEXELS as u64 * 4, TEXELS as u64 * 4);
        }
    }

    /// Free the GPU resources now (dropping frees nothing on WebGPU).
    pub fn destroy(&self) {
        self.cells.destroy();
        self.params.destroy();
        self.standing.destroy();
        self.pass.destroy();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a quarter of an export is evidence enough it takes no more;
    /// where it is not, as many again as the export at most, by tiles, then
    /// larger cells.
    #[test]
    fn a_thin_export_searches_longer_then_coarser() {
        assert_eq!(plan(400, 100.0).0, 100);
        assert_eq!(plan(4000, 1000.0).0, 512);
        let (searches, due) = plan(400, 8.0);
        assert_eq!((searches, due), (200, EVIDENCE));
        let (searches, due) = plan(400, 1.0);
        assert_eq!((searches, due), (400, 0.5));
        let thin = cell_for(3200, 1800, 1, BUDGET, due);
        assert_eq!((thin.cell, thin.tiled), (1, true));
        // Too thin for the largest tiles.
        assert!(cell_for(3200, 1800, 1, BUDGET, 0.01).cell > 1);
        assert_eq!(plan(2, 1.0).0, FEWEST);
    }

    /// A cell off its neighbours' surface joins it; an edge, a strand and
    /// an empty cell stay.
    #[test]
    fn a_lone_cell_is_mended() {
        let (near, far) = (encode(-1.0, 15), encode(1.0, 15));
        let mut sheet = vec![near; 25];
        sheet[12] = far;
        assert!((decode(mend(&sheet, 5, 0.01)[12]).0 + 1.0).abs() < 1e-5);
        // Beside another stray, at a depth of its own.
        sheet[13] = encode(3.0, 15);
        let mended = mend(&sheet, 5, 0.01);
        assert!((decode(mended[12]).0 + 1.0).abs() < 1e-5, "{:?}", decode(mended[12]));
        sheet[13] = near;
        for i in [2, 7, 17, 22] {
            sheet[i] = far;
        }
        assert_eq!(mend(&sheet, 5, 0.01), sheet, "a strand is no stray");
        let mut hole = vec![near; 25];
        hole[12] = 0;
        assert_eq!(mend(&hole, 5, 0.01), hole);
    }

    #[test]
    fn a_surface_word_reads_back() {
        for d in [-3.25f32, -1e-3, 0.5, 7.0] {
            let word = encode(d, 9);
            let (depth, opacity) = decode(word);
            assert!((depth - d).abs() <= d.abs() * 1e-5, "{d} read back as {depth}");
            assert_eq!(opacity, 9.0 / 15.0);
        }
    }

    /// 8K keeps a cell a pixel within the budget; past it cells grow, never
    /// the memory.
    #[test]
    fn the_cells_fit_the_budget() {
        let whole = cell_for(7680, 4320, 1, BUDGET, 40.0);
        assert_eq!((whole.cell, whole.tiled), (1, false));
        for (w, h) in [(12000, 9000), (19200, 10800), (30000, 30000)] {
            for due in [1.0, 40.0] {
                let Cells { cell, grid, bytes, .. } = cell_for(w, h, 4, BUDGET, due);
                assert!(cell > 1);
                assert_eq!(grid, (w.div_ceil(cell), h.div_ceil(cell)));
                assert!(bytes <= BUDGET);
            }
        }
    }
}
