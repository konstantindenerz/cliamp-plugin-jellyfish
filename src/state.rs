use crate::tempo::Scratch;
use crate::theme::{BELL, SMALL};
use std::f64::consts::TAU;

pub const BANDS: usize = 10;

// Simulation step in seconds. Independent of how often cliamp calls render.
pub const TICK: f64 = 0.025;

// Smoothing factor per tick for a rate of r per second.
pub fn per_tick(r: f64) -> f64 {
    1.0 - libm::exp(-r * TICK)
}

pub const SILENCE_STOP: f64 = 0.5; // s of silence before the jelly stops swimming
pub const SURE: f64 = 0.5; // confidence from which the jelly swims by the tempo
pub const FLUX_LEN: usize = 240; // ticks of onset history the tempo is read from (6 s)

pub const NEVER: f64 = f64::NEG_INFINITY;

// Stable pseudo-random number in [0, 1) for item i. slot selects the stream.
pub fn hash(i: f64, slot: f64) -> f64 {
    let x = libm::sin(i * 12.9898 + slot * 78.233) * 43758.5453;
    x - x.floor()
}

// The body of a jelly, in units of its bell radius. The bell is a dome
// around the y axis (y points down), from its apex at latitude 0 to its rim
// at 1. A stroke squeezes it narrow and tall and curls the rim in.
pub const ARC: f64 = 1.72; // angle from the apex to the rim, a bit past the equator
pub const HEIGHT: f64 = 0.8;
pub const SQUEEZE: f64 = 0.3;
pub const STRETCH: f64 = 0.22;
pub const CURL: f64 = 0.4;
pub const LAPPETS: f64 = 16.0; // scallops along the rim
pub const LAPPET: f64 = 0.035;
pub const WOBBLE: f64 = 0.03;

// How far the rim hangs below the middle.
pub fn rim_y() -> f64 {
    -HEIGHT * libm::cos(ARC)
}

pub const FOCAL: f64 = 8.0; // distance of the camera from the big jelly, in bell radii

// Tentacles hang from the rim, four oral arms from under the middle. Both are
// chains of nodes in the world, so they trail behind the bell.
pub const TENTACLE_LEN: f64 = 2.7;
pub const TENTACLE_NODES: usize = 16;
pub const ARM_LEN: f64 = 1.5;
pub const ARM_NODES: usize = 10;
pub const ARM_FROM: f64 = 0.16;

// Kick, snare, hi-hat. A hit is a rise over bands from..=to that tops
// mean + k * deviation of the recent rises, and floor. gap is the least
// distance between two hits in ticks: 240 kicks a minute.
pub struct Onset {
    pub from: usize,
    pub to: usize,
    pub k: f64,
    pub floor: f64,
    pub gap: u32,
    pub mean: f64,
    pub dev: f64,
    pub since: u32,
    pub over: f64,
}

impl Onset {
    fn new(from: usize, to: usize, k: f64, floor: f64, gap: u32) -> Onset {
        Onset {
            from,
            to,
            k,
            floor,
            gap,
            mean: 0.03,
            dev: 0.02,
            since: gap,
            over: 0.0,
        }
    }
}

// Cos and sin of the heading and the tip of a jelly. orient turns its body
// with them.
#[derive(Clone, Copy)]
pub struct Axis {
    pub ch: f64,
    pub sh: f64,
    pub ct: f64,
    pub st: f64,
}

impl Axis {
    const UP: Axis = Axis {
        ch: 1.0,
        sh: 0.0,
        ct: 1.0,
        st: 0.0,
    };
}

// A chain of n nodes, length long in all. It is put in place at the first
// move.
pub struct Rope {
    pub n: usize,
    pub seg: f64,
    pub angle: f64, // around the axis of the bell
    pub band: usize,
    pub phase: f64,
    pub fresh: bool,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub z: Vec<f64>,
    pub ox: Vec<f64>,
    pub oy: Vec<f64>,
    pub oz: Vec<f64>,
}

impl Rope {
    // band counts from 0, the seed of the phase from 1.
    fn new(n: usize, length: f64, angle: f64, band: usize) -> Rope {
        Rope {
            n,
            seg: length / (n - 1) as f64,
            angle,
            band,
            phase: hash(angle * 17.0 + (band + 1) as f64, 3.0) * TAU,
            fresh: true,
            x: vec![0.0; n],
            y: vec![0.0; n],
            z: vec![0.0; n],
            ox: vec![0.0; n],
            oy: vec![0.0; n],
            oz: vec![0.0; n],
        }
    }
}

// A jelly lives in a layer at depth d: 1 for the big one, less for those
// further back. x, y and z are in that layer, in bell radii of the big one.
pub struct Jelly {
    pub seed: f64,
    pub size: f64,
    pub depth: f64,
    pub ramp: usize,
    pub x: f64,
    pub y: f64,
    pub z: f64, // towards the camera
    pub vx: f64,
    pub vy: f64,
    pub vz: f64,
    // Its axis leans sideways by heading and tips towards the camera by tip.
    // Each stroke sets a new aim for both, and the jelly turns to it while
    // it glides, so it swims in curves.
    pub heading: f64,
    pub tip: f64,
    pub aim_heading: f64,
    pub aim_tip: f64,
    pub strokes: u32,
    pub turn_at: f64, // time from which a stroke picks the next aim
    pub axis: Axis,
    pub spin: f64,
    pub twirl_at: f64, // time of the last drop it spun on
    pub twirl: f64,    // how far the bell has turned in that spin, and how far
    pub swirl: f64,    // the roots of the tentacles go along
    pub stroke_at: f64,
    pub contract: f64, // s the last stroke took to contract, and to relax
    pub relax: f64,
    pub peak: f64, // squeeze at the end of the contraction
    pub push: f64, // and how hard that stroke pushes
    pub from: f64, // and at its start
    pub c: f64,    // squeeze now, about 0..1
    pub due: f64,  // time of its next stroke, for the small ones
    pub tentacles: Vec<Rope>,
    pub arms: Vec<Rope>,
}

impl Jelly {
    fn new(seed: f64, size: f64, depth: f64, tentacles: usize, nodes: usize, ramp: usize) -> Jelly {
        let mut j = Jelly {
            seed,
            size,
            depth,
            ramp,
            x: 0.0,
            y: 0.0,
            z: 0.0,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            heading: 0.0,
            tip: 0.0,
            aim_heading: 0.0,
            aim_tip: 0.0,
            strokes: 0,
            turn_at: 0.0,
            axis: Axis::UP,
            spin: hash(seed, 1.0) * TAU,
            twirl_at: NEVER,
            twirl: 0.0,
            swirl: 0.0,
            stroke_at: NEVER,
            contract: 0.3,
            relax: 0.8,
            peak: 0.0,
            push: 0.0,
            from: 0.0,
            c: 0.0,
            due: f64::INFINITY,
            tentacles: Vec::with_capacity(tentacles),
            arms: Vec::with_capacity(4),
        };
        for i in 1..=tentacles {
            let angle = (i as f64 - 0.5) / tentacles as f64 * TAU;
            let length = TENTACLE_LEN * (0.8 + 0.4 * hash(seed + i as f64, 2.0));
            j.tentacles
                .push(Rope::new(nodes, length, angle, (i - 1) % BANDS));
        }
        for i in 1..=4 {
            let angle = (i as f64 - 0.5) / 4.0 * TAU;
            let n =
                (nodes as f64 * ARM_NODES as f64 / TENTACLE_NODES as f64 + 0.5).floor() as usize;
            let length = ARM_LEN * (0.9 + 0.2 * hash(seed + i as f64, 4.0));
            j.arms.push(Rope::new(n, length, angle, i - 1));
        }
        j
    }
}

// A vortex ring a stroke leaves behind.
#[derive(Clone, Copy)]
pub struct Ring {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub dx: f64,
    pub dy: f64,
    pub dz: f64,
    pub axis: Axis,
    pub size: f64,
    pub depth: f64,
    pub at: f64,
    pub strength: f64,
}

const UNUSED: Ring = Ring {
    x: 0.0,
    y: 0.0,
    z: 0.0,
    dx: 0.0,
    dy: 0.0,
    dz: 0.0,
    axis: Axis::UP,
    size: 1.0,
    depth: 1.0,
    at: NEVER,
    strength: 0.0,
};

// The big jelly or one of the small ones.
#[derive(Clone, Copy, PartialEq)]
pub enum Who {
    Hero,
    Company(usize),
}

// The record every module reads, so all of its fields are pub.
pub struct State {
    pub tentacles: usize, // of the big jelly
    pub company_size: usize,

    pub played: f64, // s of playback; stands still while paused
    pub time: f64,   // s of everything, also pauses
    pub loud: f64,   // overall level, smoothed, 0..1
    pub playing: bool,
    // In a pause the water holds its breath. hush is how fast time still
    // runs, from 1 down to 0; slow is the time it has to run.
    pub hush: f64,
    pub slow: f64,
    pub mute: f64, // s left in which hits are ignored
    pub has_prev: bool,

    // Tempo. flux is a ring of the onset strength per tick, the newest at
    // flux_head. beat is the period in s (0 = none yet), beat_at the time of
    // a beat. rival is a period that may take over, rival_count how many
    // checks in a row it has won.
    pub flux: [f64; FLUX_LEN],
    pub flux_head: usize,
    pub since_tempo: u32, // ticks
    pub beat: f64,
    pub beat_at: f64,
    pub confidence: f64, // 0..1
    pub rival: f64,
    pub rival_count: u32,
    pub beats: u64, // beats so far, for the weak strokes
    pub scratch: Scratch,

    // Slow averages of the top three bands and of all of them. Music with
    // hardly any highs, like lo-fi, counts as calm.
    pub avg_top: f64,
    pub avg_all: f64,
    pub calm: bool,

    // Drops: a short energy average against a long one.
    pub energy_fast: f64,
    pub energy_slow: f64,
    pub drop_at: f64,
    pub drop: f64, // envelope, 0..1
    // A mid average against a very long one: how loud this part of the
    // track is, -1 to 1. low is how long it has been clearly quieter.
    pub energy_mid: f64,
    pub energy_long: f64,
    pub swell: f64,
    pub low: f64,
    pub loud_part: bool, // the mid average is up, until it falls back
    pub burst: u32,      // strokes left of the drop
    pub heard: f64,      // s of sound since the last silence
    pub quiet: f64,      // s of silence

    // thump is the pulse of the beat and snap that of the snare: both jump
    // on a hit and decay right away. predicted_at is the last beat that came
    // from the tempo instead of a kick.
    pub thump: f64,
    pub snap: f64,
    pub predicted_at: f64,
    pub beat_phase: f64,

    pub kick_at: f64,
    pub snare_at: f64,
    pub snare_side: usize, // 0 or 1
    pub hat_count: i64,
    pub hat_at: f64,
    pub hat_strength: f64,

    // Range of each band. Starts inverted, so the first frame sets it.
    pub band_min: [f64; BANDS],
    pub band_max: [f64; BANDS],
    pub level: [f64; BANDS], // each band within its range, smoothed
    pub prev: [f64; BANDS],
    pub typical: [f64; 3],        // usual hit strength per drum
    pub last_bands: [f64; BANDS], // the bands of the previous frame

    pub onsets: [Onset; 3],

    // The camera follows the big jelly. Its speed smears the snow.
    pub cam_x: f64,
    pub cam_y: f64,
    pub cam_vx: f64,
    pub cam_vy: f64,
    pub pace: f64, // how fast the big jelly rises, averaged over a few strokes
    // How lively the water is: 1 up to TEMPO_FROM BPM, more above. flow is
    // the time of the water, which runs faster with it.
    pub tempo: f64,
    pub flow: f64,

    // What the panel shows, in bell radii: half its width, and how far it
    // reaches above and below the middle of the bell.
    pub view_half: f64,
    pub view_up: f64,
    pub view_down: f64,

    pub rings: [Ring; 6], // the vortex rings the strokes leave behind
    pub ring_count: usize,

    pub hero: Jelly,
    pub company: Vec<Jelly>,
}

impl State {
    pub fn new(tentacles: usize, company_size: usize) -> State {
        let mut s = State {
            tentacles,
            company_size,
            played: 0.0,
            time: 0.0,
            loud: 0.0,
            playing: false,
            hush: 1.0,
            slow: 0.0,
            mute: 0.0,
            has_prev: false,
            flux: [0.0; FLUX_LEN],
            flux_head: FLUX_LEN - 1,
            since_tempo: 0,
            beat: 0.0,
            beat_at: 0.0,
            confidence: 0.0,
            rival: 0.0,
            rival_count: 0,
            beats: 0,
            scratch: Scratch::new(),
            avg_top: 0.0,
            avg_all: 0.0,
            calm: false,
            energy_fast: 0.0,
            energy_slow: 0.0,
            drop_at: NEVER,
            drop: 0.0,
            energy_mid: 0.0,
            energy_long: 0.0,
            swell: 0.0,
            low: 0.0,
            loud_part: false,
            burst: 0,
            heard: 0.0,
            quiet: SILENCE_STOP,
            thump: 0.0,
            snap: 0.0,
            predicted_at: NEVER,
            beat_phase: 0.0,
            kick_at: NEVER,
            snare_at: NEVER,
            snare_side: 0,
            hat_count: 0,
            hat_at: NEVER,
            hat_strength: 0.0,
            band_min: [1.0; BANDS],
            band_max: [0.0; BANDS],
            level: [0.0; BANDS],
            prev: [0.0; BANDS],
            typical: [0.0; 3],
            last_bands: [0.0; BANDS],
            onsets: [
                Onset::new(0, 2, 2.0, 0.05, 10),
                Onset::new(3, 5, 2.0, 0.04, 8),
                Onset::new(6, 9, 1.8, 0.025, 6),
            ],
            cam_x: 0.0,
            cam_y: 0.0,
            cam_vx: 0.0,
            cam_vy: 0.0,
            pace: 0.0,
            tempo: 1.0,
            flow: 0.0,
            view_half: 2.0,
            view_up: 1.0,
            view_down: 3.0,
            rings: [UNUSED; 6],
            ring_count: 0,
            hero: Jelly::new(1.0, 1.0, 1.0, tentacles, TENTACLE_NODES, BELL),
            company: Vec::with_capacity(company_size),
        };
        for i in 1..=company_size {
            let i = i as f64;
            let size = 0.32 + 0.12 * hash(i, 5.0);
            let depth = 0.55 + 0.2 * hash(i, 6.0);
            let mut j = Jelly::new(i * 7.0 + 3.0, size, depth, 8, 9, SMALL);
            j.x = (hash(i, 7.0) - 0.5) * 6.0;
            j.y = (hash(i, 8.0) - 0.6) * 4.0;
            s.company.push(j);
        }
        s
    }

    pub fn reset(&mut self) {
        *self = State::new(self.tentacles, self.company_size);
    }
}
