use crate::state::{BANDS, FLUX_LEN, NEVER, SILENCE_STOP, SURE, State, TICK, Who, hash, per_tick};

// The tempo is read every TEMPO_EVERY ticks. Hi-hats count half in the flux,
// or the eighths pass for the beat.
const TEMPO_EVERY: u32 = 20;
const FLUX_WEIGHT: [f64; 3] = [1.0, 1.0, 0.5];
// The drums, in the order of the onsets.
const KICK: usize = 0;
const SNARE: usize = 1;
const HAT: usize = 2;

// It strokes on every beat, so it swims faster to faster music. Above ACCENT
// BPM every other stroke squeezes less, or it would look like it flails. It
// still pushes as hard, so faster is always faster.
const ACCENT: f64 = 120.0;
const WEAK: f64 = 0.55;
const KICK_GAP: f64 = 0.9; // s between strokes on kicks, while there is no tempo
const LEAST_GAP: f64 = 0.3; // s between strokes on the beat, when the beat was just re-read
const IDLE_GAP: f64 = 1.7; // s between strokes when there is music but no beat
const IDLE_STRENGTH: f64 = 0.55;
const BURST: u32 = 2; // extra strokes of a drop
const BURST_GAP: f64 = 0.42;

// A drop: the short energy average jumps above the long one.
const DROP_RATIO: f64 = 1.5;
const DROP_FLOOR: f64 = 0.12;
const DROP_GAP: f64 = 8.0; // s between drops
const DROP_WARMUP: f64 = 4.0; // s of music before a drop counts
pub(crate) const SILENCE: f64 = 0.02;
const NEW_TRACK: f64 = 3.0; // s of silence after which the music counts as another track
const MUTE: f64 = 0.3; // s without hits after a break, while the bands rise again
const DROP_RISE: f64 = 0.15;
const DROP_FADE: f64 = 2.0;
const DROP_LIFE: f64 = 5.0;
// A lift: the music comes back to LIFT_BACK of its long average after
// LIFT_BREAK s below LIFT_LOW of it, or a part of it is LIFT_LOUD times as
// loud. A chorus after a verse, a drop after a break.
const LIFT_BREAK: f64 = 1.5;
const LIFT_LOW: f64 = 0.6;
const LIFT_BACK: f64 = 0.8;
const LIFT_LOUD: f64 = 1.25;

// A predicted beat fires LEAD seconds early, because the bands lag the
// sound.
const LEAD: f64 = 0.05;
const BEAT_THUMP: f64 = 0.7; // its thump at full confidence

const HIT_TYPICAL: f64 = 0.6; // strength of a hit as strong as the recent ones
const HAT_WAIT: u32 = 2; // no hi-hat within this many ticks of a snare

const BAND_RELAX: f64 = 0.08; // how fast the range of a band closes in, per second
const BAND_SPAN: f64 = 0.12; // its least width

// The rates per second. They go through per_tick where they are used.
const K_MID: f64 = 0.5;
const K_LONG: f64 = 0.05;
const K_LOUD: f64 = 1.5;
const K_LEVEL_UP: f64 = 12.0;
const K_LEVEL_DOWN: f64 = 6.0;
const K_FAST: f64 = 4.0;
pub(crate) const K_SLOW: f64 = 0.15;
const K_THUMP: f64 = 8.0;
const K_SNAP: f64 = 11.0;

// cliamp smooths the bands and hands over their state at the end of a frame,
// with a faster attack than release. These are its two rates.
const EASE_UP: f64 = 34.0;
const EASE_DOWN: f64 = 10.0;

// In a pause everything slows down to a stop within HUSH seconds, and then
// the picture stands still. cliamp redraws a paused plugin only every 1.5 s,
// so anything that kept moving would jump.
const HUSH: f64 = 1.0;

impl State {
    // Tracks each band against its own recent range. Returns the overall
    // loudness, 0..1.
    fn track_levels(&mut self, bands: &[f64; BANDS]) -> f64 {
        let (lo, hi, level) = (&mut self.band_min, &mut self.band_max, &mut self.level);
        let mut loud = 0.0;
        for i in 0..BANDS {
            let b = bands[i];
            hi[i] = f64::max(b, hi[i] - BAND_RELAX * TICK);
            lo[i] = f64::min(b, lo[i] + BAND_RELAX * TICK);
            let v = (b - lo[i]) / f64::max(hi[i] - lo[i], BAND_SPAN);
            let old = level[i];
            level[i] = old + (v - old) * per_tick(if v > old { K_LEVEL_UP } else { K_LEVEL_DOWN });
            loud += v / BANDS as f64;
        }
        loud
    }

    fn thump(&mut self, strength: f64) {
        self.thump = f64::max(self.thump, strength);
    }

    // The big jelly strokes, and the small ones answer a moment later.
    fn push_off(&mut self, strength: f64, push: Option<f64>) {
        self.stroke(Who::Hero, strength, push);
        let period = if self.beat > 0.0 { self.beat } else { 1.2 };
        for j in &mut self.company {
            j.due = self.time + period * (0.35 + 0.3 * hash(j.seed, 10.0));
        }
    }

    // Thumps on the beats of the tempo, so the jelly also glows where no
    // kick was found, and strokes on them.
    fn predict_beat(&mut self) {
        if self.beat <= 0.0 {
            return;
        }
        let beats = (self.played + LEAD - self.beat_at) / self.beat;
        let phase = beats - beats.floor();
        // The phase wraps on a beat. It can also wrap when the tempo was
        // just re-read, so require most of a beat since the last one. The
        // phase is followed also while the beat is unsure, so the first beat
        // after that lands where it should.
        // Not in silence: the tempo is trusted for seconds after the sound
        // has stopped, and the bell would go on pulsing.
        let sound = self.quiet < SILENCE_STOP;
        if sound
            && self.confidence >= SURE
            && phase < self.beat_phase
            && self.played - self.predicted_at > 0.6 * self.beat
        {
            self.predicted_at = self.played;
            self.thump(BEAT_THUMP * self.confidence);
            self.beats += 1;
            if self.time - self.hero.stroke_at >= LEAST_GAP {
                if self.burst > 0 {
                    // The strokes of a drop: full ones, on the beat.
                    self.burst -= 1;
                    self.push_off(1.0, None);
                } else {
                    let weak = 60.0 / self.beat > ACCENT && self.beats.is_multiple_of(2);
                    let strength = 0.7 + 0.3 * self.loud;
                    self.push_off(strength * if weak { WEAK } else { 1.0 }, Some(strength));
                }
            }
        }
        self.beat_phase = phase;
    }

    // Strokes without a beat: on kicks while the tempo is unsure, slow ones
    // to music without drums, and the burst of a drop.
    fn free_strokes(&mut self) {
        let since = self.time - self.hero.stroke_at;
        if self.quiet >= SILENCE_STOP {
            self.burst = 0; // the drop is over
        } else if self.burst > 0 && self.confidence < SURE && since >= BURST_GAP {
            self.burst -= 1;
            self.push_off(1.0, None);
        } else if self.confidence < SURE && since >= IDLE_GAP {
            self.push_off(IDLE_STRENGTH, None);
        }
    }

    // Finds kick, snare and hi-hat as rises, not levels, so a loud bass line
    // doesn't hide the kicks.
    fn detect_hits(&mut self, bands: &[f64; BANDS]) {
        let mut flux = 0.0;
        if self.has_prev {
            let prev = &self.prev;
            for (part, o) in self.onsets.iter_mut().enumerate() {
                let mut rise = 0.0;
                for i in o.from..=o.to {
                    rise += f64::max(0.0, bands[i] - prev[i]);
                }
                flux += rise * FLUX_WEIGHT[part];
                let threshold = f64::max(o.mean + o.k * o.dev, o.floor);
                o.over = rise / threshold;
                o.mean = o.mean * 0.92 + rise * 0.08;
                o.dev = o.dev * 0.92 + (rise - o.mean).abs() * 0.08;
            }
            for part in 0..self.onsets.len() {
                let o = &self.onsets[part];
                let over = o.over;
                let mut hit = over > 1.0 && o.since + 1 >= o.gap;
                if part == HAT {
                    // A snare is noise from the mids up, so highs that rise
                    // right after one are not a hi-hat.
                    hit = hit && self.onsets[SNARE].since > HAT_WAIT;
                }
                let since = self.onsets[part].since;
                self.onsets[part].since = if hit { 0 } else { since + 1 };
                if hit && self.mute <= 0.0 {
                    // Rate the hit against the recent ones, or every kick
                    // looks hard.
                    let usual = self.typical[part];
                    let mut strength = HIT_TYPICAL;
                    if usual > 0.0 {
                        strength = f64::min(1.0, HIT_TYPICAL * over / usual);
                        self.typical[part] = usual + (over - usual) * 0.2;
                    } else {
                        self.typical[part] = over;
                    }
                    match part {
                        KICK => {
                            // A ring of light runs down the bell.
                            self.kick_at = self.played;
                            self.thump(strength);
                            if self.confidence < SURE && self.time - self.hero.stroke_at >= KICK_GAP
                            {
                                self.push_off(0.6 + 0.4 * strength, None);
                            }
                        }
                        SNARE => {
                            // Light runs down the tentacles, one half of them
                            // at a time.
                            self.snare_at = self.played;
                            self.snare_side = 1 - self.snare_side;
                            self.snap = f64::max(self.snap, strength);
                            // Sometimes the highs of a snare rise a tick
                            // before its mids. Take that hi-hat back.
                            if self.played - self.hat_at < (HAT_WAIT as f64 + 0.5) * TICK {
                                self.hat_count -= 1;
                                self.hat_at = NEVER;
                            }
                        }
                        _ => {
                            self.hat_count += 1;
                            self.hat_at = self.played;
                            self.hat_strength = strength;
                        }
                    }
                }
            }
        }
        self.has_prev = true;
        self.prev = *bands;
        self.flux_head = (self.flux_head + 1) % FLUX_LEN;
        self.flux[self.flux_head] = flux;
    }

    // Finds drops in the raw energy. A drop makes the jelly bloom.
    fn detect_drop(&mut self, energy: f64) {
        if energy < SILENCE {
            self.quiet += TICK;
        } else {
            // A shorter silence is a break, and the music coming back after
            // it can be a drop.
            if self.quiet >= NEW_TRACK {
                self.forget_tempo();
                self.heard = 0.0;
            }
            self.quiet = 0.0;
            if self.heard == 0.0 {
                // A track that starts out of silence is no drop.
                self.energy_fast = energy;
                self.energy_slow = energy;
                self.energy_mid = energy;
                self.energy_long = energy;
                self.low = 0.0;
                self.loud_part = false;
            }
            self.heard += TICK;
        }
        self.energy_fast += (energy - self.energy_fast) * per_tick(K_FAST);
        // During warm-up the long average follows as fast as the short one.
        let k = if self.heard < DROP_WARMUP {
            K_FAST
        } else {
            K_SLOW
        };
        self.energy_slow += (energy - self.energy_slow) * per_tick(k);
        let warm = self.heard < DROP_WARMUP;
        self.energy_mid += (energy - self.energy_mid) * per_tick(if warm { K_FAST } else { K_MID });
        self.energy_long +=
            (energy - self.energy_long) * per_tick(if warm { K_FAST } else { K_LONG });
        let long = f64::max(self.energy_long, SILENCE);
        self.swell = ((self.energy_mid / long - 1.0) * 2.5).clamp(-1.0, 1.0);
        // Only the start of a loud part counts.
        let mut lift = !self.loud_part && self.energy_mid > LIFT_LOUD * long;
        if lift {
            self.loud_part = true;
        } else if self.energy_mid < long {
            self.loud_part = false;
        }
        if self.energy_fast < LIFT_LOW * long {
            self.low += TICK;
        } else if self.energy_fast > LIFT_BACK * long {
            lift = lift || self.low >= LIFT_BREAK;
            self.low = 0.0;
        }
        let jump = (self.energy_fast > DROP_RATIO * self.energy_slow || lift)
            && self.energy_fast > DROP_FLOOR;
        if jump && !warm && self.played - self.drop_at > DROP_GAP {
            self.drop_at = self.played;
            self.hero.twirl_at = self.time;
            // With a beat to go by, the next beats are full strokes. Without
            // one it pushes off right away and a few times after that.
            if self.confidence >= SURE {
                self.burst = BURST + 1;
            } else {
                self.burst = BURST;
                self.push_off(1.0, None);
            }
        }
        let age = self.played - self.drop_at;
        self.drop = if age < 0.0 || age > DROP_LIFE {
            0.0
        } else if age < DROP_RISE {
            age / DROP_RISE
        } else {
            libm::exp(-(age - DROP_RISE) / DROP_FADE)
        };
    }

    // The bands at share `after` of the way through a frame of span seconds.
    fn between(&self, bands: &[f64; BANDS], after: f64, span: f64) -> [f64; BANDS] {
        let up = (1.0 - libm::exp(-EASE_UP * after * span)) / (1.0 - libm::exp(-EASE_UP * span));
        let down =
            (1.0 - libm::exp(-EASE_DOWN * after * span)) / (1.0 - libm::exp(-EASE_DOWN * span));
        let from = &self.last_bands;
        let mut mid = [0.0; BANDS];
        for i in 0..BANDS {
            let change = bands[i] - from[i];
            mid[i] = from[i] + change * if change > 0.0 { up } else { down };
        }
        mid
    }

    // One tick of playback.
    fn step(&mut self, bands: &[f64; BANDS]) {
        self.hush = 1.0;
        self.slow = 0.0;
        self.loud += (self.track_levels(bands) - self.loud) * per_tick(K_LOUD);
        self.played += TICK;
        self.time += TICK;
        if !self.playing {
            // The bands rise out of the break. That is no drum hit.
            self.has_prev = false;
            self.mute = MUTE;
            self.playing = true;
        }
        self.mute = f64::max(0.0, self.mute - TICK);
        self.thump -= self.thump * per_tick(K_THUMP);
        self.snap -= self.snap * per_tick(K_SNAP);
        self.detect_hits(bands);
        self.predict_beat();
        self.since_tempo += 1;
        if self.since_tempo >= TEMPO_EVERY {
            self.since_tempo = 0;
            self.estimate_tempo();
        }
        let mut sum = 0.0;
        for b in bands {
            sum += b;
        }
        self.detect_drop(sum / BANDS as f64);
        self.update_calm(
            (bands[BANDS - 3] + bands[BANDS - 2] + bands[BANDS - 1]) / 3.0,
            sum / BANDS as f64,
        );
        self.free_strokes();
        self.swim(true);
    }

    // The last tick of a frame gets the bands as cliamp gave them, the ticks
    // before it get the bands on the way there. missed is the playback no
    // frame was rendered for, in seconds.
    pub fn play(&mut self, bands: &[f64; BANDS], steps: usize, missed: f64) {
        // A NaN or an infinity would spread through the levels into every
        // color. NaN fails both comparisons.
        let mut clean = [0.0; BANDS];
        for i in 0..BANDS {
            let b = bands[i];
            clean[i] = if b > f64::NEG_INFINITY && b < f64::INFINITY {
                b
            } else {
                0.0
            };
        }
        let bands = &clean;
        // The music played on through the gap. The clock and the onset
        // history skip it too, or the beats are counted from where they were
        // and the jelly strokes between them for a few seconds.
        let skipped = (missed / TICK + 0.5).floor();
        self.played += skipped * TICK;
        for _ in 0..f64::min(skipped, FLUX_LEN as f64) as usize {
            self.flux_head = (self.flux_head + 1) % FLUX_LEN;
            self.flux[self.flux_head] = 0.0;
        }
        if !self.playing {
            // Nothing to ease from after a break.
            self.last_bands = *bands;
        }
        for i in 1..steps {
            let mid = self.between(bands, i as f64 / steps as f64, steps as f64 * TICK);
            self.step(&mid);
        }
        self.step(bands);
        self.last_bands = *bands;
    }

    // One tick of a pause. Returns whether anything moved.
    pub fn rest(&mut self) -> bool {
        self.playing = false;
        if self.hush <= 0.0 {
            return false;
        }
        self.hush = f64::max(0.0, self.hush - TICK / HUSH);
        self.slow += TICK * self.hush * self.hush;
        if self.slow < TICK {
            return true;
        }
        self.slow -= TICK;
        self.time += TICK;
        self.thump -= self.thump * per_tick(K_THUMP);
        self.snap -= self.snap * per_tick(K_SNAP);
        self.swim(false);
        true
    }
}
