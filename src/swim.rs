use crate::state::{
    ARC, ARM_FROM, Axis, BANDS, CURL, FOCAL, HEIGHT, Jelly, LAPPET, LAPPETS, Ring, Rope, SQUEEZE,
    STRETCH, SURE, State, TENTACLE_LEN, TICK, WOBBLE, Who, hash, per_tick, rim_y,
};
use std::f64::consts::{PI, TAU};

// s of a stroke, at most
const CONTRACT: f64 = 0.3;
const RELAX: f64 = 0.8;
const OVERSHOOT: f64 = 0.12; // how far the bell flares out while it relaxes
const THRUST: f64 = 6.0; // bell radii/s² while it contracts
const DRAG: f64 = 2.2; // per second
const SINK: f64 = 0.18; // bell radii/s² down when it doesn't swim
const SPIN: f64 = 0.1; // rad/s around its axis
const TWIRL_TIME: f64 = 1.4; // s a whole turn takes on a drop
const SWIRL: f64 = 0.6; // rad the roots of the tentacles turn along, at most
// Most it leans sideways and tips towards or away from the camera, and most
// it aims for with a stroke.
const LEAN: f64 = 0.8;
const TIP: f64 = 0.7;
const AIM_LEAN: f64 = 0.7;
const AIM_TIP: f64 = 0.6;
// The rates per second. They go through per_tick where they are used.
const K_TURN: f64 = 0.9;
const CAM_X: f64 = 0.35; // per second, at tempo 1
const K_CAM_Y: f64 = 2.4;
const K_PACE: f64 = 0.6;
// Faster music makes it swim harder and the water flow faster. Up to
// TEMPO_FROM BPM, like lo-fi, it swims as it likes to.
const TEMPO_FROM: f64 = 70.0;
const TEMPO_MAX: f64 = 2.5;
const K_TEMPO: f64 = 0.5;
// How close it comes and how far it goes.
const NEAR: f64 = 2.0;
const FAR: f64 = -3.0;

// The water: drag per tick, a slow sinking and a current that sways the
// chains, more with the band of each tentacle.
const DAMP: f64 = 0.92;
// Share of the pull of the chain that doesn't turn into speed. Without it a
// lunge flings the tentacles up over the bell.
const CALM: f64 = 0.8;
const FALL: f64 = 1.6; // bell radii/s²
const SWAY: f64 = 0.45;
const SWAY_LOUD: f64 = 0.9;

const RING_LIFE: f64 = 1.8;

// The state of the water a jelly moves through in a tick.
#[derive(Clone, Copy)]
struct Water {
    time: f64,
    tempo: f64,
    flow: f64,
    level: [f64; BANDS],
}

// What the camera sees, for putting small jellies back in view.
#[derive(Clone, Copy)]
struct View {
    time: f64,
    cam_x: f64,
    cam_y: f64,
    half: f64,
    up: f64,
    down: f64,
}

// Squeeze of the bell at age s into a stroke.
fn squeeze(j: &Jelly, age: f64) -> f64 {
    if age < j.contract {
        let u = age / j.contract;
        return j.from + (j.peak - j.from) * u * u * (3.0 - 2.0 * u);
    }
    let u = (age - j.contract) / j.relax;
    if u >= 1.0 {
        return 0.0;
    }
    j.peak * (1.0 - u) * (1.0 - u) * (1.0 + 2.0 * u) - OVERSHOOT * j.peak * libm::sin(PI * u)
}

// A point on the surface of the bell at latitude f and angle a, in the body
// of j: before it leans and tips, in its own bell radii.
pub fn bell_point(j: &Jelly, time: f64, f: f64, a: f64) -> (f64, f64, f64) {
    let c = j.c;
    let t = f * (ARC + CURL * c);
    let mut r = (1.0 - SQUEEZE * c) * libm::sin(t);
    let a = a + j.spin + j.twirl;
    r *= 1.0
        + WOBBLE * f * libm::sin(3.0 * a + 1.3 * time + j.seed)
        + LAPPET * libm::pow(f, 8.0) * libm::cos(LAPPETS * a);
    (
        r * libm::cos(a),
        -HEIGHT * (1.0 + STRETCH * c) * libm::cos(t),
        r * libm::sin(a),
    )
}

// Turns a point of a body into an offset from its middle in the world:
// tipped, leaned and scaled to its size.
pub fn orient(axis: &Axis, size: f64, x: f64, y: f64, z: f64) -> (f64, f64, f64) {
    let y1 = y * axis.ct - z * axis.st;
    let z1 = y * axis.st + z * axis.ct;
    (
        (x * axis.ch - y1 * axis.sh) * size,
        (x * axis.sh + y1 * axis.ch) * size,
        z1 * size,
    )
}

// Moves rope r of a jelly of size by a tick. ax, ay, az is where it hangs,
// in the world.
fn move_rope(r: &mut Rope, size: f64, flow: f64, anchor: (f64, f64, f64), push: f64) {
    let (ax, ay, az) = anchor;
    let n = r.n;
    let seg = r.seg * size;
    if r.fresh {
        r.fresh = false;
        for i in 0..n {
            r.x[i] = ax;
            r.y[i] = ay + i as f64 * seg;
            r.z[i] = az;
            r.ox[i] = r.x[i];
            r.oy[i] = r.y[i];
            r.oz[i] = r.z[i];
        }
    }
    r.x[0] = ax;
    r.y[0] = ay;
    r.z[0] = az;
    let tt = TICK * TICK * size;
    let wave = flow * 0.9 + r.phase;
    for i in 1..n {
        let (px, py, pz) = (r.x[i], r.y[i], r.z[i]);
        let bend = wave + (i + 1) as f64 * 0.35;
        r.x[i] = px + (px - r.ox[i]) * DAMP + push * libm::sin(bend) * tt;
        r.y[i] = py + (py - r.oy[i]) * DAMP + FALL * tt;
        r.z[i] = pz + (pz - r.oz[i]) * DAMP + push * libm::cos(bend * 0.8) * tt;
        r.ox[i] = px;
        r.oy[i] = py;
        r.oz[i] = pz;
    }
    // Each node keeps its distance to the one before. Pulling them in order
    // from the root is stable, and it is all a chain in water needs.
    for i in 1..n {
        let dx = r.x[i] - r.x[i - 1];
        let dy = r.y[i] - r.y[i - 1];
        let dz = r.z[i] - r.z[i - 1];
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        let (mut nx, mut ny, mut nz) = (r.x[i - 1], r.y[i - 1] + seg, r.z[i - 1]);
        if d > 1e-9 {
            let k = seg / d;
            nx += dx * k;
            ny = ny - seg + dy * k;
            nz += dz * k;
        }
        r.ox[i] += (nx - r.x[i]) * CALM;
        r.oy[i] += (ny - r.y[i]) * CALM;
        r.oz[i] += (nz - r.z[i]) * CALM;
        r.x[i] = nx;
        r.y[i] = ny;
        r.z[i] = nz;
    }
}

// lean is added to the aim of the heading, to keep j in view.
fn move_jelly(j: &mut Jelly, w: &Water, lean: f64, active: bool) {
    let age = w.time - j.stroke_at;
    j.c = squeeze(j, age);
    let thrust = if active && age < j.contract {
        THRUST * j.push * w.tempo
    } else {
        0.0
    };

    // Turning back is part of the aim: away from the camera when it came
    // close, and the other way round.
    let k_turn = per_tick(K_TURN);
    let heading = (j.aim_heading + lean).clamp(-LEAN, LEAN);
    let tip = (j.aim_tip + 0.3 * j.z).clamp(-TIP, TIP);
    j.heading += (heading - j.heading) * k_turn;
    j.tip += (tip - j.tip) * k_turn;
    j.axis = Axis {
        ch: libm::cos(j.heading),
        sh: libm::sin(j.heading),
        ct: libm::cos(j.tip),
        st: libm::sin(j.tip),
    };

    // It pushes along its axis, which points up out of the apex.
    let push = thrust * TICK;
    let slow = 1.0 - DRAG * TICK;
    j.vx = (j.vx + j.axis.sh * j.axis.ct * push) * slow;
    j.vy = (j.vy - j.axis.ch * j.axis.ct * push + SINK * TICK) * slow;
    j.vz = (j.vz - j.axis.st * push) * slow;
    let mv = j.size * TICK;
    j.x += j.vx * mv;
    j.y += j.vy * mv;
    j.z = (j.z + j.vz * mv).clamp(FAR, NEAR);
    j.spin += SPIN * TICK;
    // On a drop the bell spins once around its axis, easing in and out. The
    // tentacles only twist a little and then hang as before, or they would
    // fly out like a skirt.
    let u = (w.time - j.twirl_at) / TWIRL_TIME;
    if (0.0..=1.0).contains(&u) {
        j.twirl = TAU * u * u * (3.0 - 2.0 * u);
        j.swirl = SWIRL * libm::sin(PI * u);
    } else {
        j.twirl = 0.0;
        j.swirl = 0.0;
    }

    for k in 0..j.tentacles.len() {
        let r = &j.tentacles[k];
        let (px, py, pz) = bell_point(j, w.time, 1.0, r.angle - j.twirl + j.swirl);
        let (bx, by, bz) = orient(&j.axis, j.size, px, py, pz);
        let push = SWAY + SWAY_LOUD * w.level[r.band];
        let anchor = (j.x + bx, j.y + by, j.z + bz);
        move_rope(&mut j.tentacles[k], j.size, w.flow, anchor, push);
    }
    let under = rim_y() * 0.5;
    for k in 0..j.arms.len() {
        let a = j.arms[k].angle + j.spin;
        let reach = ARM_FROM * (1.0 - SQUEEZE * j.c);
        let (bx, by, bz) = orient(
            &j.axis,
            j.size,
            reach * libm::cos(a),
            under,
            reach * libm::sin(a),
        );
        let anchor = (j.x + bx, j.y + by, j.z + bz);
        move_rope(&mut j.arms[k], j.size, w.flow, anchor, SWAY);
    }
}

// Puts a small jelly that left the view back in on the other side.
fn shift(j: &mut Jelly, dx: f64, dy: f64) {
    j.x += dx;
    j.y += dy;
    for r in j.tentacles.iter_mut().chain(j.arms.iter_mut()) {
        for i in 0..r.n {
            r.x[i] += dx;
            r.ox[i] += dx;
            r.y[i] += dy;
            r.oy[i] += dy;
        }
    }
}

// index counts the small jellies from 1.
fn wrap(j: &mut Jelly, v: &View, index: f64) {
    // Further away it covers less of the panel, so the view reaches further
    // at its depth.
    let d = j.depth * FOCAL / (FOCAL - j.z);
    // Where it comes in: above the panel with all of its tentacles, or just
    // below it. It leaves a bit further out, so it doesn't bounce.
    let top = v.cam_y - v.up / d - j.size * (TENTACLE_LEN * 1.2 + 1.0);
    let bottom = v.cam_y + v.down / d + j.size;
    let wide = v.half / d + 2.0 * j.size;
    let x = (j.x - v.cam_x) / wide;
    if j.y > bottom + j.size {
        // The camera rose past it: in again from above, somewhere else.
        let side = (hash(index + v.time, 9.0) - 0.5) * 1.6 * wide;
        let (dx, dy) = (v.cam_x + side - j.x, top - j.y);
        shift(j, dx, dy);
    } else if j.y < top - j.size {
        let dy = bottom - j.y;
        shift(j, 0.0, dy);
    } else if x.abs() > 1.0 {
        shift(j, -2.0 * wide * if x > 0.0 { 1.0 } else { -1.0 }, 0.0);
    }
}

// How far a vortex ring has come at age s: it slows down and widens.
pub fn ring_state(age: f64) -> Option<(f64, f64, f64)> {
    let u = age / RING_LIFE;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    Some((0.9 * (1.0 - libm::exp(-age * 1.8)), 0.75 + 0.7 * u, 1.0 - u))
}

impl State {
    // push is how hard it pushes, if not as hard as it squeezes.
    pub fn stroke(&mut self, who: Who, strength: f64, push: Option<f64>) {
        let time = self.time;
        // On a fast beat it squeezes quicker and glides less, so the next
        // stroke doesn't catch it half open. Without a beat it can trust, it
        // takes its time.
        let beat = if self.beat > 0.0 && self.confidence >= SURE {
            self.beat
        } else {
            1.2
        };
        let j = match who {
            Who::Hero => &mut self.hero,
            Who::Company(i) => &mut self.company[i],
        };
        j.from = j.c;
        j.peak = j.c.max(strength);
        j.push = j.c.max(push.unwrap_or(strength));
        j.stroke_at = time;
        j.contract = CONTRACT.min(0.38 * beat);
        j.relax = RELAX.min(0.9 * beat);
        // A real jelly steers by squeezing one side harder. Here a stroke
        // picks the next direction every two to four seconds, and the jelly
        // swims a curve towards it. By time, not by strokes, so it doesn't
        // wag to fast music.
        j.strokes += 1;
        if time >= j.turn_at {
            let n = j.strokes as f64 + j.seed * 7.0;
            j.turn_at = time + 2.2 + 2.0 * hash(n, 50.0);
            j.aim_heading = (2.0 * hash(n, 51.0) - 1.0) * AIM_LEAN;
            j.aim_tip = (2.0 * hash(n, 52.0) - 1.0) * AIM_TIP;
        }
        // The water the bell pushes out rolls up into a ring.
        let (rx, ry, rz) = orient(&j.axis, j.size, 0.0, rim_y(), 0.0);
        let (ax, ay, az) = orient(&j.axis, j.size, 0.0, 1.0, 0.0);
        let ring = Ring {
            x: j.x + rx,
            y: j.y + ry,
            z: j.z + rz,
            dx: ax / j.size,
            dy: ay / j.size,
            dz: az / j.size,
            axis: j.axis,
            size: j.size,
            depth: j.depth,
            at: time,
            strength,
        };
        self.ring_count += 1;
        let slot = self.ring_count % self.rings.len();
        self.rings[slot] = ring;
    }

    // active is false during a pause: nobody strokes, everybody drifts.
    pub fn swim(&mut self, active: bool) {
        let mut tempo = 1.0;
        if self.beat > 0.0 && self.confidence >= SURE {
            tempo = (60.0 / self.beat / TEMPO_FROM).clamp(1.0, TEMPO_MAX);
        }
        self.tempo += (tempo - self.tempo) * per_tick(K_TEMPO);
        self.flow += self.tempo * TICK;
        let water = Water {
            time: self.time,
            tempo: self.tempo,
            flow: self.flow,
            level: self.level,
        };
        // The camera follows it sideways only loosely, so its curves show.
        // When it gets too far off the middle it turns back.
        let lean = -0.2 * (self.hero.x - self.cam_x);
        move_jelly(&mut self.hero, &water, lean, active);
        let view = View {
            time: self.time,
            cam_x: self.cam_x,
            cam_y: self.cam_y,
            half: self.view_half,
            up: self.view_up,
            down: self.view_down,
        };
        for i in 0..self.company.len() {
            // An answer that was due in a pause is dropped.
            if self.time >= self.company[i].due || !active {
                if active {
                    self.stroke(Who::Company(i), 0.8, None);
                }
                self.company[i].due = f64::INFINITY;
            }
            let j = &mut self.company[i];
            move_jelly(j, &water, 0.0, active);
            wrap(j, &view, (i + 1) as f64);
        }
        // The camera rises at the pace of the jelly and closes in on it, so
        // a stroke shows as a lunge but the jelly stays in its place.
        let (x, y) = (self.cam_x, self.cam_y);
        let hero = &self.hero;
        self.pace += (hero.vy * hero.size - self.pace) * per_tick(K_PACE);
        // Faster music, faster swimming: the camera keeps up sideways.
        self.cam_x = x + (hero.x - x) * per_tick(CAM_X * self.tempo);
        self.cam_y = y + (hero.y - y) * per_tick(K_CAM_Y) + self.pace * TICK;
        self.cam_vx = (self.cam_x - x) / TICK;
        self.cam_vy = (self.cam_y - y) / TICK;
    }
}
