// Points are passed as plain coordinates, so the argument lists get long.
#![allow(clippy::too_many_arguments)]

use crate::state::{FOCAL, HEIGHT, Jelly, Rope, SQUEEZE, STRETCH, State, TENTACLE_LEN, hash};
use crate::swim::{bell_point, orient, ring_state};
use crate::theme::{
    ARM, BELL, BLOOM, CORE, CORE_LEVELS, Colors, GLOW_LEVELS, HOT, LIT, RAMP, RESET, SMALL, SNOW,
    STEPS, TENTACLE,
};
use std::f64::consts::{PI, TAU};

pub const MAX_LOD: usize = 4;

// The camera looks down on the jelly a little, so the rings of the bell are
// ellipses and its top shows.
const PITCH: f64 = 0.32;

// Bell radii the panel is high: the whole jelly in a tall panel, only the
// bell and the start of its tentacles in a flat one.
const TALL: f64 = 4.1;
const FLAT: f64 = 2.0;
const WIDE: f64 = 3.4; // and wide, at least

// Grid of the bell, by lod: points around it and rings from apex to rim.
const AROUND: [usize; MAX_LOD] = [48, 40, 32, 24];
const LATITUDES: [usize; MAX_LOD] = [12, 10, 8, 7];
const MERIDIANS: [usize; MAX_LOD] = [16, 10, 8, 8];
const GLITTER: [usize; MAX_LOD] = [420, 320, 220, 120];
const SNOW_SHARE: [f64; MAX_LOD] = [1.0, 0.75, 0.5, 0.3];
const MAX_SNOW: usize = 400;

// The most points the grid and a polygon to fill can have.
const GRID: usize = (LATITUDES[0] + 1) * AROUND[0];
const POLYGON: usize = AROUND[0];

// What the pulse of the beat does: brighter lines and more glow.
const EDGE_PUMP: f64 = 1.5;
const GLOW_PUMP: f64 = 1.6;
const KICK_FLASH: f64 = 0.15; // s the whole bell is brighter after a kick
const SNARE_FLASH: f64 = 0.25; // and the arms and the core after a snare
const GLOW_RING: f64 = 0.12; // glow one ring of the bell adds
// Glow of the outline of the bell seen from the side, and its pink.
const SIDE_GLOW: f64 = 0.45;
const SIDE_CORE: f64 = 0.25;
const CORE_GLOW: f64 = 0.5;

const KICK_RUN: f64 = 0.35; // s the light of a kick takes from the apex to the rim
const SNARE_RUN: f64 = 0.7; // and that of a snare down a tentacle
const FLASH: f64 = 0.15; // s a hi-hat lights the glitter
const STREAK: f64 = 0.08; // s of motion the snow is smeared over

// Braille bit of each dot in a cell, row by row.
pub const DOT: [u8; 8] = [1, 8, 2, 16, 4, 32, 64, 128];

// An empty cell.
const EMPTY: &str = "\u{2800}";

// The color of ramp at share f of the way along it, at level.
fn ink(ramp: usize, f: f64, level: f64) -> usize {
    let step = (f.clamp(0.0, 1.0) * (STEPS - 1) as f64 + 0.5).floor() as usize;
    (ramp - 1) * RAMP + step * LIT + f64::max(1.0, f64::min(LIT as f64, level)) as usize
}

// Some(x) if x is in 0..=1.1.
fn running(x: f64) -> Option<f64> {
    (0.0..=1.1).contains(&x).then_some(x)
}

pub struct Canvas {
    pub lod: usize, // level of detail: 1 draws everything, higher numbers less

    // pulse scales how much of the beat shows: 0 is off, 2 is double.
    pulse: f64,
    cp: f64,
    sp: f64,

    // Braille glyph of each dot pattern, and a row of empty cells.
    glyph: Vec<String>,
    blank: String,

    // Fixed places of the glitter on the bell and of the snow in the water.
    glitter_f: Vec<f64>,
    glitter_a: Vec<f64>,
    snow_u: Vec<f64>,
    snow_v: Vec<f64>,
    snow_d: Vec<f64>,
    snow_big: Vec<bool>,

    // Per cell: its dots, its color and the level of that color. glow and
    // pink are the background of each row as difference arrays, with one
    // entry more than the row has cells.
    dots: Vec<u8>,
    inks: Vec<usize>,
    levels: Vec<f64>,
    glow: Vec<f64>,
    pink: Vec<f64>,

    // Panel size in dots and in cells.
    w: f64,
    h: f64,
    cols: usize,
    rows: usize,

    // Where the middle of the bell goes, bell radius in dots.
    half_w: f64,
    mid_y: f64,
    unit: f64,

    // s.thump and s.snap, scaled by pulse.
    thump: f64,
    snap: f64,
    glow_on: bool,

    // The thing put places things around, set by aim.
    base_x: f64,
    base_y: f64,
    base_z: f64,
    base_k: f64,

    // Scratch: the grid of the bell on the panel, and depth towards the
    // camera per point, -1 at the back to 1 at the front.
    gx: [f64; GRID],
    gy: [f64; GRID],
    gz: [f64; GRID],
    px: [f64; POLYGON],
    py: [f64; POLYGON],
}

impl Canvas {
    pub fn new(pulse: f64) -> Canvas {
        let glyph = (0..=255u8)
            .map(|mask| char::from_u32(0x2800 + mask as u32).unwrap().to_string())
            .collect();
        let glitter = 1..=GLITTER[0];
        let snow = 1..=MAX_SNOW;
        Canvas {
            lod: 1,
            pulse,
            cp: libm::cos(PITCH),
            sp: libm::sin(PITCH),
            glyph,
            blank: String::new(),
            glitter_f: glitter
                .clone()
                .map(|g| hash(g as f64, 30.0).sqrt() * 0.95)
                .collect(),
            glitter_a: glitter.map(|g| hash(g as f64, 31.0) * TAU).collect(),
            snow_u: snow.clone().map(|i| hash(i as f64, 32.0)).collect(),
            snow_v: snow.clone().map(|i| hash(i as f64, 33.0)).collect(),
            snow_d: snow
                .clone()
                .map(|i| 0.25 + 0.7 * libm::pow(hash(i as f64, 34.0), 2.0))
                .collect(),
            snow_big: snow.map(|i| hash(i as f64, 35.0) < 0.04).collect(),
            dots: Vec::new(),
            inks: Vec::new(),
            levels: Vec::new(),
            glow: Vec::new(),
            pink: Vec::new(),
            w: 0.0,
            h: 0.0,
            cols: 0,
            rows: 0,
            half_w: 0.0,
            mid_y: 0.0,
            unit: 0.0,
            thump: 0.0,
            snap: 0.0,
            glow_on: false,
            base_x: 0.0,
            base_y: 0.0,
            base_z: 0.0,
            base_k: 0.0,
            gx: [0.0; GRID],
            gy: [0.0; GRID],
            gz: [0.0; GRID],
            px: [0.0; POLYGON],
            py: [0.0; POLYGON],
        }
    }

    // Sets the panel size and writes what it shows into s.
    pub fn resize(&mut self, s: &mut State, rows: usize, cols: usize) {
        self.cols = cols;
        self.rows = rows;
        self.w = (cols * 2) as f64;
        self.h = (rows * 4) as f64;
        self.blank = EMPTY.repeat(cols);
        self.dots = vec![0; rows * cols];
        self.inks = vec![0; rows * cols];
        self.levels = vec![f64::NEG_INFINITY; rows * cols];
        self.glow = vec![0.0; rows * (cols + 1)];
        self.pink = vec![0.0; rows * (cols + 1)];
        // A flat panel zooms in on the bell, a tall one shows it all.
        let tall = ((rows as f64 - 8.0) / 20.0).clamp(0.0, 1.0);
        self.unit = f64::max(
            1.0,
            f64::min(self.w / WIDE, self.h / (FLAT + (TALL - FLAT) * tall)),
        );
        self.half_w = self.w / 2.0;
        self.mid_y = self.unit * (0.3 + HEIGHT + 0.25 * tall);
        s.view_half = self.half_w / self.unit;
        s.view_up = self.mid_y / self.unit;
        s.view_down = (self.h - self.mid_y) / self.unit;
    }

    // Draws a line between two points on the panel, in dots. It is clipped
    // to the panel first, so a long line only costs its visible part.
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    fn seg(&mut self, mut x0: f64, mut y0: f64, x1: f64, y1: f64, ink: usize, level: f64) {
        let (w, h) = (self.w, self.h);
        let (mut dx, mut dy) = (x1 - x0, y1 - y0);
        let (mut t0, mut t1) = (0.0, 1.0);
        if dx > 0.0 {
            t0 = f64::max(t0, -x0 / dx);
            t1 = f64::min(t1, (w - 0.001 - x0) / dx);
        } else if dx < 0.0 {
            t0 = f64::max(t0, (w - 0.001 - x0) / dx);
            t1 = f64::min(t1, -x0 / dx);
        } else if !(x0 >= 0.0 && x0 < w) {
            return;
        }
        if dy > 0.0 {
            t0 = f64::max(t0, -y0 / dy);
            t1 = f64::min(t1, (h - 0.001 - y0) / dy);
        } else if dy < 0.0 {
            t0 = f64::max(t0, (h - 0.001 - y0) / dy);
            t1 = f64::min(t1, -y0 / dy);
        } else if !(y0 >= 0.0 && y0 < h) {
            return;
        }
        if !(t0 <= t1) {
            return;
        }
        (x0, y0) = (x0 + dx * t0, y0 + dy * t0);
        (dx, dy) = (dx * (t1 - t0), dy * (t1 - t0));
        let steps = f64::max(dx.abs(), dy.abs()).floor() + 1.0;
        (dx, dy) = (dx / steps, dy / steps);
        for i in 0..=steps as usize {
            // Rounding can still leave a point just off the panel.
            self.dot(x0 + dx * i as f64, y0 + dy * i as f64, ink, level);
        }
    }

    fn dot(&mut self, x: f64, y: f64, ink: usize, level: f64) {
        if x >= 0.0 && x < self.w && y >= 0.0 && y < self.h {
            let (xi, yi) = (x.floor() as usize, y.floor() as usize);
            let c = yi / 4 * self.cols + xi / 2;
            self.dots[c] |= DOT[yi % 4 * 2 + xi % 2];
            if level >= self.levels[c] {
                self.inks[c] = ink;
                self.levels[c] = level;
            }
        }
    }

    // Adds amount of glow to the glow or the pink in the cells under the
    // polygon in px, py (in dots). It is scanned row by row, so it has to
    // be about convex.
    fn fill(&mut self, pink: bool, n: usize, amount: f64) {
        if n < 3 || !self.glow_on {
            return;
        }
        let (px, py) = (&self.px[..n], &self.py[..n]);
        let buf = if pink { &mut self.pink } else { &mut self.glow };
        let (mut top, mut foot) = (f64::INFINITY, f64::NEG_INFINITY);
        for &y in py {
            top = f64::min(top, y);
            foot = f64::max(foot, y);
        }
        (top, foot) = (top / 4.0, foot / 4.0);
        let from = f64::max(0.0, (top + 0.5).floor());
        let to = f64::min(self.rows as f64 - 1.0, (foot - 0.5).floor());
        if from > to {
            return;
        }
        for row in from as usize..=to as usize {
            let y = (row as f64 + 0.5) * 4.0;
            let (mut left, mut right) = (f64::INFINITY, f64::NEG_INFINITY);
            let (mut from_x, mut from_y) = (px[n - 1], py[n - 1]);
            for k in 0..n {
                let (to_x, to_y) = (px[k], py[k]);
                if (from_y <= y) != (to_y <= y) {
                    let x = from_x + (to_x - from_x) * (y - from_y) / (to_y - from_y);
                    left = f64::min(left, x);
                    right = f64::max(right, x);
                }
                (from_x, from_y) = (to_x, to_y);
            }
            let first = f64::max(0.0, (left / 2.0 + 0.5).floor());
            let last = f64::min(self.cols as f64 - 1.0, (right / 2.0 - 0.5).floor());
            if first <= last {
                let at = row * (self.cols + 1) + first as usize;
                buf[at] += amount;
                buf[at + (last - first) as usize + 1] -= amount;
            }
        }
    }

    // put turns an offset from the middle of the thing being drawn into a
    // place on the panel, and returns how far it is towards the camera.
    // Everything is in perspective: a jelly that comes closer grows, and
    // its near side is a bit larger than its far side. aim sets the thing.
    fn aim(&mut self, s: &State, x: f64, y: f64, z: f64, depth: f64) {
        self.base_x = x - s.cam_x;
        self.base_y = y - s.cam_y;
        self.base_z = z;
        self.base_k = self.unit * depth * FOCAL;
    }

    fn put(&self, (wx, wy, wz): (f64, f64, f64)) -> (f64, f64, f64) {
        let vy = wy * self.cp + wz * self.sp;
        let vz = wz * self.cp - wy * self.sp;
        let k = self.base_k / f64::max(FOCAL / 4.0, FOCAL - self.base_z - vz);
        (
            self.half_w + (self.base_x + wx) * k,
            self.mid_y + (self.base_y + vy) * k,
            vz,
        )
    }

    // A point on the bell of j at latitude f and angle a, on the panel.
    fn put_bell(&self, s: &State, j: &Jelly, f: f64, a: f64) -> (f64, f64, f64) {
        let (x, y, z) = bell_point(j, s.time, f, a);
        self.put(orient(&j.axis, j.size, x, y, z))
    }

    // Draws a chain as a line through its nodes.
    fn draw_rope(
        &mut self,
        s: &State,
        j: &Jelly,
        r: &Rope,
        ramp: usize,
        dim: f64,
        lit_at: Option<f64>,
    ) {
        let n = r.n;
        let loud = s.level[r.band];
        let (mut x0, mut y0) = (0.0, 0.0);
        for i in 0..n {
            let (x1, y1, front) = self.put((r.x[i] - j.x, r.y[i] - j.y, r.z[i] - j.z));
            if i > 0 {
                let along = i as f64 / (n - 1) as f64;
                let mut level =
                    4.0 + (1.2 * front / j.size + 1.5 * loud + 0.5 - 2.5 * along).floor() - dim;
                let mut color = ink(ramp, along, level);
                if let Some(lit_at) = lit_at
                    && (along - lit_at).abs() < 0.14
                {
                    color = ink(HOT, 0.0, LIT as f64);
                    level = LIT as f64 - dim;
                }
                self.seg(x0, y0, x1, y1, color, level);
            }
            (x0, y0) = (x1, y1);
        }
    }

    // An oral arm: a ribbon of three strands that ruffle around the chain.
    fn draw_arm(&mut self, s: &State, j: &Jelly, r: &Rope, k: f64, ramp: usize, dim: f64) {
        let n = r.n;
        let time = s.time;
        for strand in -1..=1 {
            let strand = strand as f64;
            let (mut x0, mut y0) = (0.0, 0.0);
            for i in 0..n {
                let (cx, cy, front) = self.put((r.x[i] - j.x, r.y[i] - j.y, r.z[i] - j.z));
                // Across the chain, from the node before to the one after.
                let (a, b) = (i.saturating_sub(1), usize::min(n - 1, i + 1));
                let (tx, ty) = (r.x[b] - r.x[a], r.y[b] - r.y[a]);
                let len = (tx * tx + ty * ty).sqrt() + 1e-9;
                let along = i as f64 / (n - 1) as f64;
                let width = 0.09
                    * j.size
                    * k
                    * (1.0 - 0.5 * along)
                    * (0.6
                        + 0.4
                            * libm::sin(
                                (i + 1) as f64 * 1.9 + time * 2.1 + strand * 2.0 + r.phase,
                            ));
                let x1 = cx - ty / len * width * strand;
                let y1 = cy + tx / len * width * strand;
                if i > 0 {
                    let level = 4.0 + (front / j.size + 0.5).floor()
                        - if strand == 0.0 { 0.0 } else { 1.0 }
                        - dim;
                    self.seg(x0, y0, x1, y1, ink(ramp, along, level), 4.0 - dim);
                }
                (x0, y0) = (x1, y1);
            }
        }
    }

    // Four horseshoes inside the bell, around its axis, the way a moon jelly
    // has them. Their glow is the pink in the middle.
    fn draw_core(&mut self, s: &State, j: &Jelly, bloom: bool, lift: f64) {
        let c = j.c;
        let y = -HEIGHT * 0.35 * (1.0 + STRETCH * c);
        let reach = 0.4 * (1.0 - SQUEEZE * c);
        // In a bloom a level brighter, but not white: the horseshoes keep
        // their shape against the pink glow.
        let level = 5.0 + lift + if bloom { 1.0 } else { 0.0 } + (2.0 * s.level[0] + 0.5).floor();
        for q in 0..4 {
            let at = j.spin + j.twirl + (q as f64 + 0.5) * PI / 2.0;
            let (mx, mz) = (reach * libm::cos(at), reach * libm::sin(at));
            for lp in 0..2 {
                let radius = (0.22 - 0.06 * lp as f64) * (1.0 - 0.5 * SQUEEZE * c);
                let level = level - lp as f64;
                let (mut x0, mut y0) = (0.0, 0.0);
                for i in 0..=12 {
                    // The gap of the horseshoe faces the axis.
                    let a = at + PI + 0.8 + i as f64 / 12.0 * (TAU - 1.6);
                    let (x1, y1, _) = self.put(orient(
                        &j.axis,
                        j.size,
                        mx + radius * libm::cos(a),
                        y,
                        mz + radius * libm::sin(a),
                    ));
                    if i > 0 {
                        self.seg(x0, y0, x1, y1, ink(CORE, i as f64 / 12.0, level), level);
                    }
                    (x0, y0) = (x1, y1);
                    if lp == 0 {
                        self.px[i] = x1;
                        self.py[i] = y1;
                    }
                }
            }
            self.fill(true, 13, CORE_GLOW);
        }
    }

    // Draws jelly j. dim takes that many levels off all its colors.
    fn draw_jelly(&mut self, s: &State, j: &Jelly, dim: f64) {
        self.aim(s, j.x, j.y, j.z, j.depth);
        let (ox, oy, _) = self.put((0.0, 0.0, 0.0));
        let size = j.size;
        let k = self.base_k / (FOCAL - j.z);
        let reach = size * k * (TENTACLE_LEN * 1.25 + 1.5);
        if ox < -reach || ox > self.w + reach || oy < -reach || oy > self.h + reach {
            return;
        }
        // Far off it fades a little.
        let dim = dim + if j.z < -1.2 { 1.0 } else { 0.0 };
        let bloom = s.drop > 0.3;
        let ramp = if j.ramp == BELL && bloom {
            BLOOM
        } else {
            j.ramp
        };
        let lod = self.lod - 1;
        let (mut around, mut latitudes) = (AROUND[lod], LATITUDES[lod]);
        let hero = std::ptr::eq(j, &s.hero);
        if !hero {
            (around, latitudes) = (around / 2, latitudes / 2);
        }

        // The grid of the bell: latitude 0 is the apex, around wraps. gz is
        // -1 at the back of the bell and 1 at its front.
        for row in 0..=latitudes {
            let f = row as f64 / latitudes as f64;
            for m in 0..around {
                let (x, y, front) = self.put_bell(s, j, f, m as f64 / around as f64 * TAU);
                let at = row * around + m;
                (self.gx[at], self.gy[at], self.gz[at]) = (x, y, front / size);
            }
        }

        // Only the big one reacts to the drums. A kick runs a ring of light
        // from the apex down to the rim.
        let wave = if hero {
            running((s.played - s.kick_at) / KICK_RUN)
        } else {
            None
        };
        // Right after it the whole bell is brighter, and so is a loud part
        // of the track. A quiet part keeps the light it has.
        let mut pump = 0.0;
        if hero {
            pump = (EDGE_PUMP * self.thump + 0.5).floor() + f64::max(0.0, (s.swell + 0.5).floor());
            pump += if s.played - s.kick_at < KICK_FLASH {
                3.0
            } else {
                0.0
            };
        }
        // In a bloom the lines light up, so they stand out from the green
        // glow behind them.
        let mut back = 0.0;
        if hero && bloom {
            pump += 2.0;
            back = 1.0;
        }

        // Glow first: each ring of the bell adds some, so it is densest in
        // the middle and fades out to the rim.
        for row in (2..=latitudes).step_by(2) {
            for m in 0..around {
                let at = row * around + m;
                self.px[m] = self.gx[at];
                self.py[m] = self.gy[at];
            }
            self.fill(false, around, GLOW_RING * if hero { 2.0 } else { 0.8 });
        }
        // From the side the rings are thin and hardly add any glow, so the
        // bell would go dark. Its outline makes up for that, the more the
        // closer it comes to a side view. Seen as usual or from above it
        // adds nothing.
        if hero {
            let (_, _, depth) = self.put(orient(&j.axis, size, 0.0, -1.0, 0.0));
            let side = f64::max(0.0, 1.0 - depth.abs() / (size * self.sp));
            if side > 0.0 {
                // The left edge goes down the first half, the right edge
                // comes back up the second.
                let n = 2 * (latitudes + 1);
                for row in 0..=latitudes {
                    let (mut left, mut right) = (row * around, row * around);
                    for m in 1..around {
                        let at = row * around + m;
                        if self.gx[at] < self.gx[left] {
                            left = at;
                        } else if self.gx[at] > self.gx[right] {
                            right = at;
                        }
                    }
                    (self.px[row], self.py[row]) = (self.gx[left], self.gy[left]);
                    (self.px[n - 1 - row], self.py[n - 1 - row]) = (self.gx[right], self.gy[right]);
                }
                self.fill(false, n, SIDE_GLOW * side);
                // The gonads sit in the upper half, so the pink goes there.
                let half = latitudes / 2 + 1;
                for i in 0..half {
                    self.px[half + i] = self.px[n - half + i];
                    self.py[half + i] = self.py[n - half + i];
                }
                self.fill(true, 2 * half, SIDE_CORE * side);
            }
        }

        // Tentacles and arms behind the bell are drawn before it, but colors
        // go by level anyway, so the order only matters for ties.
        let snare = if hero && self.snap > 0.1 {
            running((s.played - s.snare_at) / SNARE_RUN)
        } else {
            None
        };
        for (i, r) in j.tentacles.iter().enumerate() {
            if !r.fresh {
                // Every other tentacle, counted from 1.
                let lit = snare.filter(|_| (i + 1) % 2 == s.snare_side);
                self.draw_rope(s, j, r, if hero { TENTACLE } else { SMALL }, dim, lit);
            }
        }
        // A snare also lights the arms and the core for a moment.
        let lift = if hero && s.played - s.snare_at < SNARE_FLASH {
            1.0
        } else {
            0.0
        };
        for r in &j.arms {
            if !r.fresh {
                self.draw_arm(s, j, r, k, if hero { ARM } else { SMALL }, dim - lift);
            }
        }
        if hero {
            self.draw_core(s, j, bloom, lift);
        }

        // Every third ring of the grid, and the rim. Their back half is
        // faint, so the front reads as glass in front of it.
        for row in 2..=latitudes {
            let rim = row == latitudes;
            if rim || row % 3 == 0 || !hero {
                let f = row as f64 / latitudes as f64;
                let base = 3.0 + pump + if rim { 1.0 } else { 0.0 } - dim;
                for m in 0..around {
                    let a = row * around + m;
                    let b = row * around + (m + 1) % around;
                    let front = (self.gz[a] + self.gz[b]) / 2.0;
                    let (ax, ay, bx, by) = (self.gx[a], self.gy[a], self.gx[b], self.gy[b]);
                    if front > 0.0 {
                        let level = base + (1.5 * front + 0.5).floor();
                        self.seg(ax, ay, bx, by, ink(ramp, f, level), level);
                    } else if rim || front > -0.6 {
                        let level = if rim { 2.0 } else { 1.0 } + back - dim;
                        self.seg(ax, ay, bx, by, ink(ramp, f, level), level);
                    }
                }
            }
        }
        // The ring of light of the kick, with a fainter one trailing it. It
        // is a ring of its own, not one of the grid, so it runs smoothly.
        if let Some(wave) = wave {
            for trail in 0..2 {
                let trail_f = trail as f64;
                let f = wave - 0.07 * trail_f;
                if f > 0.05 && f <= 1.0 {
                    let (mut x0, mut y0, mut z0) = (0.0, 0.0, 0.0);
                    for m in 0..=around {
                        let (x, y, front) = self.put_bell(s, j, f, m as f64 / around as f64 * TAU);
                        if m > 0 {
                            if front + z0 > 0.0 {
                                let color = if trail == 0 {
                                    ink(HOT, 0.0, LIT as f64)
                                } else {
                                    ink(ramp, f, LIT as f64)
                                };
                                self.seg(x0, y0, x, y, color, LIT as f64 - trail_f);
                            } else {
                                let level = 3.0 - trail_f;
                                self.seg(x0, y0, x, y, ink(ramp, f, level), level);
                            }
                        }
                        (x0, y0, z0) = (x, y, front);
                    }
                }
            }
        }

        // Radial canals from the apex to the rim, on the front.
        let every = usize::max(1, around / MERIDIANS[lod]);
        for m in (0..around).step_by(every) {
            for row in 0..latitudes {
                let (a, b) = (row * around + m, (row + 1) * around + m);
                let front = (self.gz[a] + self.gz[b]) / 2.0;
                if front > -0.15 {
                    let level = 2.0 + pump + (1.5 * front + 0.5).floor() - dim;
                    let color = ink(ramp, (row as f64 + 0.5) / latitudes as f64, level);
                    self.seg(self.gx[a], self.gy[a], self.gx[b], self.gy[b], color, level);
                }
            }
        }

        // Glitter: dots on the front of the bell that come and go, faster
        // and more of them with the highs. A hi-hat lights them up.
        if !hero {
            return;
        }
        let highs = (s.level[7] + s.level[8] + s.level[9]) / 3.0;
        let flash = if s.played - s.hat_at < FLASH {
            s.hat_strength
        } else {
            0.0
        };
        let share = 0.3 + 0.4 * highs;
        let turn = (s.time * 7.0).floor() + (s.hat_count * 13) as f64;
        let lit_slot = 37.0 + s.hat_count.rem_euclid(5) as f64;
        for g in 0..GLITTER[lod] {
            let at = (g + 1) as f64;
            if hash(at + turn * 0.731, 36.0) < share {
                let f = self.glitter_f[g];
                let (x, y, front) = self.put_bell(s, j, f, self.glitter_a[g]);
                if front > 0.0 {
                    if hash(at, lit_slot) < flash * 0.9 {
                        self.dot(x, y, ink(HOT, 0.0, LIT as f64), LIT as f64);
                    } else {
                        self.dot(x, y, ink(ramp, f, 3.0 + pump), 3.0 + pump);
                    }
                }
            }
        }
    }

    // The rings of water the strokes leave behind: dotted ellipses that
    // sink away from the bell and widen, tilted like the bell was.
    fn draw_rings(&mut self, s: &State) {
        for ring in &s.rings {
            let Some((back, radius, left)) = ring_state(s.time - ring.at) else {
                continue;
            };
            let size = ring.size;
            let back = back * size;
            self.aim(
                s,
                ring.x + ring.dx * back,
                ring.y + ring.dy * back,
                ring.z + ring.dz * back,
                ring.depth,
            );
            let level = (1.0
                + 2.5 * left * ring.strength * if ring.depth == 1.0 { 1.0 } else { 0.5 })
            .floor();
            let color = ink(BELL, 1.0, level);
            let (mut x0, mut y0) = (0.0, 0.0);
            for i in 0..=36 {
                let a = i as f64 / 36.0 * TAU;
                let (x1, y1, _) = self.put(orient(
                    &ring.axis,
                    size,
                    radius * libm::cos(a),
                    0.0,
                    radius * libm::sin(a),
                ));
                if i % 2 == 0 && i > 0 {
                    self.seg(x0, y0, x1, y1, color, level);
                }
                (x0, y0) = (x1, y1);
            }
        }
    }

    // Marine snow: specks at different depths that drift down and slide by
    // as the camera moves. Fast moves smear them.
    fn draw_snow(&mut self, s: &State) {
        let n = (f64::min(MAX_SNOW as f64, (self.cols * self.rows) as f64 / 10.0)
            * SNOW_SHARE[self.lod - 1])
            .floor() as usize;
        let pad = 4.0;
        let (tw, th) = (self.w + 2.0 * pad, self.h + 2.0 * pad);
        let flash = s.played - s.hat_at < FLASH;
        let twinkle_slot = s.hat_count.rem_euclid(17) as f64 + 40.0;
        for i in 0..n {
            let d = self.snow_d[i];
            let k = self.unit * d;
            let x = (self.snow_u[i] * tw - s.cam_x * k).rem_euclid(tw) - pad;
            let y = (self.snow_v[i] * th - s.cam_y * k + s.flow * 0.06 * k).rem_euclid(th) - pad;
            let mut level = 1.0 + (d * 2.5).floor();
            if flash && hash((i + 1) as f64, twinkle_slot) < 0.25 {
                level += 2.0;
            }
            let color = ink(SNOW, self.snow_u[i], level);
            if self.snow_big[i] {
                self.dot(x - 1.0, y, color, level);
                self.dot(x + 1.0, y, color, level);
                self.dot(x, y - 1.0, color, level);
                self.dot(x, y + 1.0, color, level);
            }
            let (sx, sy) = (s.cam_vx * k * STREAK, s.cam_vy * k * STREAK);
            if sx * sx + sy * sy > 1.0 {
                self.seg(x, y, x + sx, y + sy, color, level);
            } else {
                self.dot(x, y, color, level);
            }
        }
    }

    // Turns the cells into lines of colored Braille. A cell without dots
    // doesn't switch the foreground color; only its glow shows.
    fn encode(&mut self, s: &State, colors: &Colors) -> String {
        let bloom = s.drop > 0.3;
        let ramp = if bloom {
            &colors.glow_bloom
        } else {
            &colors.glow
        };
        // A loud part of the track makes it glow more.
        let gain = (1.0 + GLOW_PUMP * self.thump) * (1.0 + 0.4 * f64::max(0.0, s.swell));
        // 3 bytes a glyph, the rest for the colors.
        let mut out = String::with_capacity(self.rows * self.cols * 8);
        let (mut c, mut d) = (0, 0);
        for row in 0..self.rows {
            let (mut color, mut lit) = (0, 0);
            let (mut sum_a, mut sum_b) = (0.0, 0.0);
            // Most cells are empty and keep the glow of the one before.
            // Those go out in runs.
            let mut blank = 0;
            for _ in 0..self.cols {
                let (mask, more_a, more_b) = (self.dots[c], self.glow[d], self.pink[d]);
                if mask == 0 && more_a == 0.0 && more_b == 0.0 {
                    blank += 1;
                } else {
                    if blank > 0 {
                        out.push_str(&self.blank[..blank * EMPTY.len()]);
                        blank = 0;
                    }
                    if more_a != 0.0 || more_b != 0.0 {
                        self.glow[d] = 0.0;
                        self.pink[d] = 0.0;
                        sum_a += more_a;
                        sum_b += more_b;
                        let a = (f64::min(1.0, sum_a * gain) * GLOW_LEVELS as f64 + 0.5).floor();
                        let b = (f64::min(1.0, sum_b * gain) * CORE_LEVELS as f64 + 0.5).floor();
                        let key = a as usize * (CORE_LEVELS + 1) + b as usize;
                        if key != lit {
                            out.push_str(&ramp[key]);
                            lit = key;
                        }
                    }
                    if mask != 0 {
                        // The cell is read, so it is cleared for the next
                        // frame right here.
                        let i = self.inks[c];
                        self.dots[c] = 0;
                        self.levels[c] = f64::NEG_INFINITY;
                        if i != color {
                            // Two colors can share a sequence.
                            if colors.color[i] != colors.color[color] {
                                out.push_str(&colors.color[i]);
                            }
                            color = i;
                        }
                    }
                    out.push_str(&self.glyph[mask as usize]);
                }
                (c, d) = (c + 1, d + 1);
            }
            if blank > 0 {
                out.push_str(&self.blank[..blank * EMPTY.len()]);
            }
            self.glow[d] = 0.0;
            self.pink[d] = 0.0;
            d += 1;
            if color != 0 || lit != 0 {
                out.push_str(RESET);
            }
            if row + 1 < self.rows {
                out.push('\n');
            }
        }
        out
    }

    pub fn draw(&mut self, s: &State, colors: &Colors) -> String {
        self.thump = f64::min(1.5, s.thump * self.pulse);
        self.snap = f64::min(1.5, s.snap * self.pulse);
        self.glow_on = colors.glow_on;
        self.draw_snow(s);
        // The small ones are further back.
        for j in &s.company {
            self.draw_jelly(s, j, 2.0);
        }
        self.draw_rings(s);
        self.draw_jelly(s, &s.hero, 0.0);
        self.encode(s, colors)
    }
}
