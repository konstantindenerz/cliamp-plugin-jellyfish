use crate::music::{K_SLOW, SILENCE};
use crate::state::{FLUX_LEN, State, TICK, per_tick};
use std::f64::consts::SQRT_2;

// The tempo is read as a beat of LAG_MIN to LAG_MAX ticks (60 to 185 BPM).
const LAG_MIN: usize = 13;
const LAG_MAX: usize = 40;
const PRIOR_WIDTH: f64 = 1.0; // octaves
// The bands can't tell a beat from half or double of it, so the period is
// folded into one octave: FOLD to 2 * FOLD seconds (85 to 170 BPM), or 55 to
// 110 BPM for calm music. Music turns calm when the top bands hold less than
// MUFFLED of the level, and lively again above BRIGHT.
const FOLD: f64 = 0.5 / SQRT_2;
const FOLD_CALM: f64 = 0.55;
const MUFFLED: f64 = 0.045;
const BRIGHT: f64 = 0.06;
const FOLD_SLACK: f64 = 1.08; // the beat may be this far outside the octave before it's refolded
const SALIENT: f64 = 1.5; // best score against the mean score, to count as a beat
const SAME: f64 = 0.06; // periods this close are the same tempo
const MARGIN: f64 = 1.3; // another tempo has to score this much better
const RIVAL_WINS: u32 = 3; // this many checks in a row to take over
const CONF_STEP: f64 = 0.25;
const PHASES: usize = 16;

const ACF_MAX: usize = 4 * LAG_MAX + 3; // refining the period looks 3 ticks past 4 beats
const SCORES: usize = (LAG_MAX - LAG_MIN) * 4 + 1; // periods in quarter ticks from LAG_MIN
const PAD: usize = 2; // zeros on either side of the flux

// Scratch buffers of estimate_tempo: the flux oldest first with PAD zeros on
// either side, the same smoothed and less its mean, its autocorrelation by
// lag in ticks, the score per period, and the flux summed per part of a beat.
// prior is fixed.
pub struct Scratch {
    raw: [f64; FLUX_LEN + 2 * PAD],
    wave: [f64; FLUX_LEN],
    acf: [f64; ACF_MAX + 1],
    scores: [f64; SCORES],
    phases: [f64; PHASES],
    prior: [f64; SCORES],
}

impl Scratch {
    pub fn new() -> Scratch {
        // A beat also repeats at its multiples, so half and double tempo fit
        // the music just as well. prior prefers the period closest to 0.5 s.
        // It is indexed in quarter ticks from LAG_MIN, like scores.
        let mut prior = [0.0; SCORES];
        for (i, p) in prior.iter_mut().enumerate() {
            let octaves =
                libm::log((LAG_MIN as f64 + i as f64 / 4.0) * TICK / 0.5) / libm::log(2.0);
            *p = libm::exp(-0.5 * libm::pow(octaves / PRIOR_WIDTH, 2.0));
        }
        Scratch {
            raw: [0.0; FLUX_LEN + 2 * PAD],
            wave: [0.0; FLUX_LEN],
            acf: [0.0; ACF_MAX + 1],
            scores: [0.0; SCORES],
            phases: [0.0; PHASES],
            prior,
        }
    }
}

// Autocorrelation at a fractional lag.
fn acf_at(acf: &[f64], lag: f64) -> f64 {
    let whole = lag.floor() as usize;
    acf[whole] + (acf[whole + 1] - acf[whole]) * (lag - whole as f64)
}

// Where the top of a peak lies between its three samples, as an offset of
// -0.5..0.5 from the middle one.
fn peak_offset(before: f64, top: f64, after: f64) -> f64 {
    let bend = before - 2.0 * top + after;
    if bend < 0.0 {
        (0.5 * (before - after) / bend).clamp(-0.5, 0.5)
    } else {
        0.0
    }
}

// Music repeats every two beats more than every single one, and its eighths
// repeat too, so a period may be double the beat or half of it. fold_period
// moves it into the octave for the current mood.
fn fold_period(mut period: f64, calm: bool) -> f64 {
    let least = if calm { FOLD_CALM } else { FOLD };
    while period >= 2.0 * least {
        period /= 2.0;
    }
    while period < least {
        period *= 2.0;
    }
    period
}

// How well the current beat still fits: the best score near its period,
// near half of it and near double.
fn current_score(beat: f64, scores: &[f64; SCORES]) -> f64 {
    let mut best = 0.0;
    for octave in -1..=1 {
        let ticks = beat * libm::pow(2.0, octave as f64) / TICK;
        let from = ((ticks * (1.0 - SAME) - LAG_MIN as f64) * 4.0).ceil();
        let to = ((ticks * (1.0 + SAME) - LAG_MIN as f64) * 4.0).floor();
        let from = f64::max(0.0, from) as usize;
        let to = f64::min((SCORES - 1) as f64, to);
        if to < 0.0 {
            continue;
        }
        for &score in scores.iter().take(to as usize + 1).skip(from) {
            best = f64::max(best, score);
        }
    }
    best
}

impl State {
    // Decides between calm and lively from the share of the top bands, and
    // refolds the beat when that changes.
    pub(crate) fn update_calm(&mut self, top: f64, all: f64) {
        if all < SILENCE {
            return;
        }
        if self.avg_all == 0.0 {
            self.avg_top = top;
            self.avg_all = all;
        }
        self.avg_top += (top - self.avg_top) * per_tick(K_SLOW);
        self.avg_all += (all - self.avg_all) * per_tick(K_SLOW);
        let share = self.avg_top / self.avg_all;
        let mut calm = self.calm;
        if share < MUFFLED {
            calm = true;
        } else if share > BRIGHT {
            calm = false;
        }
        if calm != self.calm {
            self.calm = calm;
            if self.beat > 0.0 {
                self.beat = fold_period(self.beat, calm);
            }
        }
    }

    // Forgets the tempo and the mood, so the next track is read like the
    // first one. Otherwise lo-fi after techno swims at double tempo until
    // the slow averages have come down, which takes twenty seconds.
    pub(crate) fn forget_tempo(&mut self) {
        self.flux = [0.0; FLUX_LEN];
        self.beat = 0.0;
        self.confidence = 0.0;
        self.rival = 0.0;
        self.rival_count = 0;
        self.avg_all = 0.0; // update_calm starts over
    }

    // Reads the beat from the rises of all bands instead of the kicks alone:
    // a breakbeat has its kicks off the beat and the snare on it. The beat
    // is the lag at which the flux repeats, at its multiples too.
    pub(crate) fn estimate_tempo(&mut self) {
        let Scratch {
            raw,
            wave,
            acf,
            scores,
            phases,
            prior,
        } = &mut self.scratch;

        // A beat rarely falls on a tick, so its rise shows up a tick early
        // or late. Without smoothing, those beats don't correlate.
        let mut mean = 0.0;
        for i in 0..FLUX_LEN {
            raw[PAD + i] = self.flux[(self.flux_head + 1 + i) % FLUX_LEN];
            mean += raw[PAD + i] / FLUX_LEN as f64;
        }
        let mut power = 0.0;
        for i in 0..FLUX_LEN {
            let v = (raw[i] + 2.0 * raw[i + 1] + 3.0 * raw[i + 2] + 2.0 * raw[i + 3] + raw[i + 4])
                / 9.0;
            let v = f64::max(0.0, v - mean);
            wave[i] = v;
            power += v * v;
        }
        let (mut best, mut lag, mut total) = (0.0, 0.0, 0.0);
        if power > 1e-6 {
            for l in LAG_MIN..=ACF_MAX {
                let mut sum = 0.0;
                for t in l..FLUX_LEN {
                    sum += wave[t] * wave[t - l];
                }
                acf[l] = sum / (FLUX_LEN - l) as f64;
            }
            for i in 0..SCORES {
                let l = LAG_MIN as f64 + i as f64 / 4.0;
                let score = (acf_at(acf, l)
                    + acf_at(acf, 2.0 * l)
                    + acf_at(acf, 3.0 * l)
                    + acf_at(acf, 4.0 * l))
                    * prior[i];
                scores[i] = score;
                total += score;
                if score > best {
                    (best, lag) = (score, l);
                }
            }
        }
        if best <= 0.0 || best * (SCORES as f64) < SALIENT * total {
            // No beat in there.
            self.confidence = f64::max(0.0, self.confidence - CONF_STEP / 2.0);
            return;
        }

        // Refine the period at four beats, where it's four times as precise.
        let mut at = (4.0 * lag + 0.5).floor() as usize;
        let mut peak = acf[at];
        for (l, &v) in acf.iter().enumerate().take(at + 3).skip(at - 2) {
            if v > peak {
                (peak, at) = (v, l);
            }
        }
        let mut period = fold_period(
            (at as f64 + peak_offset(acf[at - 1], peak, acf[at + 1])) / 4.0 * TICK,
            self.calm,
        );
        // A period right at the edge of the octave lands on the other side
        // at the next check, and the strokes would double. So stay with the
        // current beat, unless that one has left the octave for good.
        let least = if self.calm { FOLD_CALM } else { FOLD };
        if self.beat > 0.0
            && (self.beat < least / FOLD_SLACK || self.beat >= 2.0 * least * FOLD_SLACK)
        {
            self.beat = fold_period(self.beat, self.calm);
        }
        if (2.0 * period - self.beat).abs() < SAME * self.beat {
            period *= 2.0;
        } else if (period / 2.0 - self.beat).abs() < SAME * self.beat {
            period /= 2.0;
        }

        if self.beat == 0.0 || (period - self.beat).abs() < SAME * self.beat {
            self.beat = if self.beat == 0.0 {
                period
            } else {
                self.beat + (period - self.beat) * 0.4
            };
            self.confidence = f64::min(1.0, self.confidence + CONF_STEP);
            self.rival_count = 0;
        } else if best > MARGIN * current_score(self.beat, scores) {
            // Another tempo fits much better. It takes over if it lasts.
            self.confidence = f64::max(0.0, self.confidence - CONF_STEP / 2.0);
            if (period - self.rival).abs() < SAME * self.rival {
                self.rival_count += 1;
            } else {
                self.rival = period;
                self.rival_count = 1;
            }
            if self.rival_count >= RIVAL_WINS {
                self.beat = period;
                self.rival_count = 0;
            }
        } else {
            // The current beat fits about as well. Dense music has many
            // periods that do; don't hop between them.
            self.confidence = f64::min(1.0, self.confidence + CONF_STEP);
            self.rival_count = 0;
        }

        // Phase: the part of the beat that collects the most flux is the
        // beat.
        let ticks = self.beat / TICK;
        *phases = [0.0; PHASES];
        for t in 1..=FLUX_LEN {
            let ago = (FLUX_LEN - t) as f64;
            let part =
                (ago.rem_euclid(ticks) / ticks * PHASES as f64).floor() as usize % PHASES + 1;
            phases[part - 1] += wave[t - 1];
        }
        let (mut most, mut part) = (0.0, 1);
        for i in 1..=PHASES {
            if phases[i - 1] > most {
                (most, part) = (phases[i - 1], i);
            }
        }
        let shift = peak_offset(
            phases[(part + PHASES - 2) % PHASES],
            most,
            phases[part % PHASES],
        );
        let ago = (part as f64 - 0.5 + shift) / PHASES as f64 * ticks;
        self.beat_at = self.played - ago * TICK;
    }
}
