package test

import (
	"bufio"
	"math"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
)

// recording is a track from testdata/bands: the bands cliamp produced for
// each tick, and the times of its drum hits in seconds.
type recording struct {
	bpm                 float64
	kicks, snares, hats []float64
	bands               [][10]float64
}

func readBands(t testing.TB, name string) recording {
	t.Helper()
	return readBandFile(t, filepath.Join("testdata", "bands", name+".txt"))
}

func readBandFile(t testing.TB, path string) recording {
	t.Helper()
	file, err := os.Open(path)
	if err != nil {
		t.Fatal(err)
	}
	defer file.Close()
	var r recording
	lines := bufio.NewScanner(file)
	lines.Buffer(nil, 1<<20)
	for lines.Scan() {
		line := lines.Text()
		key, rest, _ := strings.Cut(line, " ")
		var times []float64
		if key == "bpm" || key == "kicks" || key == "snares" || key == "hats" {
			for _, field := range strings.Fields(rest) {
				v, err := strconv.ParseFloat(field, 64)
				if err != nil {
					t.Fatal(err)
				}
				times = append(times, v)
			}
		}
		switch {
		case strings.HasPrefix(line, "#"):
		case key == "bpm":
			r.bpm = times[0]
		case key == "kicks":
			r.kicks = times
		case key == "snares":
			r.snares = times
		case key == "hats":
			r.hats = times
		default:
			var bands [10]float64
			for i := range bands {
				v, err := strconv.ParseUint(line[3*i:3*i+3], 16, 16)
				if err != nil {
					t.Fatal(err)
				}
				bands[i] = float64(v) / 4095
			}
			r.bands = append(r.bands, bands)
		}
	}
	return r
}

// strokes plays a recording, looped to secs, and returns when the big jelly
// pushed off, after the first warm seconds.
func strokes(t *testing.T, name string, secs, warm float64) []float64 {
	t.Helper()
	r := readBands(t, name)
	h := blind(t, nil)
	var at []float64
	last := h.swimmer().strokeAt
	for i := range int(secs / tick) {
		h.tick(r.bands[i%len(r.bands)], 3, 20, tick)
		if now := h.swimmer().strokeAt; now != last {
			if h.clock >= warm {
				at = append(at, h.clock)
			}
			last = now
		}
	}
	return at
}

// fold mirrors fold_period in the plugin: the beat it should settle on for a
// true beat period in seconds. The bands can't tell a beat from half or double
// of it, so the plugin takes the one between 0.35 and 0.71 s (85-170 BPM), or
// between 0.55 and 1.1 s (55-110 BPM) for calm music.
func fold(period float64, calm bool) float64 {
	least := math.Sqrt2 / 4
	if calm {
		least = 0.55
	}
	for period >= 2*least {
		period /= 2
	}
	for period < least {
		period *= 2
	}
	return period
}

// A jelly strokes on every beat, so faster music makes it swim faster.
func TestStrokesWithTheTempo(t *testing.T) {
	t.Parallel()
	var mu sync.Mutex
	count := map[string]int{}
	tracks := []struct {
		name string
		calm bool
	}{
		{"lofi", true},
		{"rock", false},
		{"house", false},
		{"techno", false},
		{"trap", false},
		{"dnb", false}, // read at half its tempo
	}
	t.Run("tracks", func(t *testing.T) {
		for _, tc := range tracks {
			t.Run(tc.name, func(t *testing.T) {
				t.Parallel()
				const secs, warm = 60, 10
				r := readBands(t, tc.name)
				at := strokes(t, tc.name, secs, warm)
				var gaps []float64
				for i := 1; i < len(at); i++ {
					gaps = append(gaps, at[i]-at[i-1])
				}
				if len(gaps) == 0 {
					t.Fatalf("%d strokes in %d s", len(at), secs-warm)
				}
				slices.Sort(gaps)
				want := fold(60/r.bpm, tc.calm)
				median := gaps[len(gaps)/2]
				t.Logf("%d strokes, median %.2f s, shortest %.2f s; want %.2f s", len(at), median, gaps[0], want)
				if math.Abs(median-want) > 0.06*want {
					t.Errorf("median gap between strokes %.2f s, want %.2f s", median, want)
				}
				if gaps[0] < 0.3 {
					t.Errorf("two strokes %.2f s apart", gaps[0])
				}
				mu.Lock()
				count[tc.name] = len(at)
				mu.Unlock()
			})
		}
	})
	// Each track is faster than the one before, except dnb.
	for i := 1; i < len(tracks)-1; i++ {
		if a, b := count[tracks[i-1].name], count[tracks[i].name]; b < a {
			t.Errorf("%s: %d strokes, fewer than %d of %s", tracks[i].name, b, a, tracks[i-1].name)
		}
	}
}

// The strokes land on the beat: next to a kick or a snare of the track.
func TestStrokesOnTheBeat(t *testing.T) {
	t.Parallel()
	for _, name := range []string{"house", "techno", "rock"} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := readBands(t, name)
			at := strokes(t, name, 29, 10)
			near := 0
			for _, s := range at {
				for _, k := range slices.Concat(r.kicks, r.snares) {
					if math.Abs(s-k) < 0.1 {
						near++
						break
					}
				}
			}
			if near < len(at)*9/10 {
				t.Errorf("%d of %d strokes next to a kick", near, len(at))
			}
		})
	}
}

// Without drums it still swims, slowly.
func TestSwimsWithoutDrums(t *testing.T) {
	t.Parallel()
	at := strokes(t, "nodrums", 30, 5)
	if len(at) < 12 || len(at) > 30 {
		t.Errorf("%d strokes in 25 s of music without drums", len(at))
	}
}

// testdata/bands holds what the spectrum analysis of cliamp makes of synthetic
// drum tracks (recorded by test/probe). The plugin has to find the drums and
// the tempo in them.
//
// 10 bands at 20 Hz can't separate everything: the body of a snare looks like
// a kick, so a lone snare also counts as kicks, and a track without a snare
// gets the odd snare from whatever else moves in the mids. Those cases have
// a share of 0, which checks nothing.
func TestHearsTheDrums(t *testing.T) {
	t.Parallel()
	const warm = 4.0 // seconds the plugin needs to learn the levels of a track
	for _, tc := range []struct {
		name                string
		kicks, snares, hats float64 // share that must be found; -1 = none may be found
		calm                bool    // nothing in the top bands, so the slow tempo range applies
	}{
		{"house", 0.95, 0.9, 0, false},
		{"techno", 0.95, 0, 0, false},
		{"rock", 0.95, 0.9, 0, false},
		{"dnb", 0.9, 0.85, 0, false},
		{"trap", 0.9, 0.9, 0, false},
		{"kick", 0.95, -1, -1, true},
		{"snare", 0, 0.95, -1, false},
		{"hats", -1, -1, 0.95, false},
		{"nodrums", -1, -1, -1, true},
		{"lofi", 0.75, 0.5, 0, true}, // soft drums
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			r := readBands(t, tc.name)
			h := blind(t, nil)
			var found [3][]float64
			var beats, confidence []float64
			last := h.numbers("__hits", 3)
			for n, bands := range r.bands {
				h.tick(bands, 3, 20, tick)
				now := h.numbers("__hits", 3)
				for i := range now {
					// The hat counter goes down again when a hat turns out to
					// be the start of a snare.
					if now[i] != last[i] && (i != 2 || now[i] > last[i]) && h.clock >= warm {
						found[i] = append(found[i], h.clock)
					}
				}
				last = now
				// The tempo needs a while to settle, so skip the first quarter.
				if 4*n >= len(r.bands) {
					state := h.swimmer()
					beats, confidence = append(beats, state.beat), append(confidence, state.confidence)
				}
			}
			for i, row := range []struct {
				name  string
				truth []float64
				share float64
			}{{"kicks", r.kicks, tc.kicks}, {"snares", r.snares, tc.snares}, {"hi-hats", r.hats, tc.hats}} {
				// A hit counts as found if the plugin reacts within 160 ms.
				caught, total := 0, 0
				used := make([]bool, len(found[i]))
				for _, at := range row.truth {
					if at < warm {
						continue
					}
					total++
					for k, f := range found[i] {
						if !used[k] && f >= at-0.03 && f <= at+0.16 {
							used[k] = true
							caught++
							break
						}
					}
				}
				t.Logf("%s: found %d of %d, %d detections in total", row.name, caught, total, len(found[i]))
				if row.share < 0 && len(found[i]) > 0 {
					t.Errorf("%d %s detected, the track has none", len(found[i]), row.name)
				}
				if row.share > 0 && float64(caught) < row.share*float64(total) {
					t.Errorf("found %d of %d %s, want %.0f%%", caught, total, row.name, 100*row.share)
				}
			}
			// Median beat and mean confidence over the rest.
			slices.Sort(beats)
			beat, want := beats[len(beats)/2], fold(60/r.bpm, tc.calm)
			mean := 0.0
			for _, v := range confidence {
				mean += v / float64(len(confidence))
			}
			t.Logf("beat %.3f s, want %.3f s; confidence %.2f", beat, want, mean)
			if math.Abs(beat-want) > 0.04*want || mean < 0.75 {
				t.Errorf("beat %.3f s, confidence %.2f; want %.3f s and at least 0.75", beat, mean, want)
			}
		})
	}
}

// The glow of the beat is high around the kicks and low in between, also
// where a kick wasn't detected. The pulse option scales how much of it is
// drawn.
func TestPulseOfTheBeat(t *testing.T) {
	t.Parallel()
	for _, name := range []string{"house", "rock", "lofi"} {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			r := readBands(t, name)
			h := blind(t, nil)
			var pulse []float64
			for _, bands := range r.bands {
				h.tick(bands, 3, 20, tick)
				pulse = append(pulse, h.numbers("__thump", 1)[0])
			}
			// Every beat of the track from its first kick on, kick or not.
			beat := 60 / r.bpm
			on, off, beats := 0.0, 0.0, 0
			for at := r.kicks[0]; at < float64(len(pulse))*tick-beat; at += beat {
				if at < 8 {
					continue // the tempo hasn't locked yet
				}
				// The peak within 150 ms of the beat, and the value half a
				// beat later.
				most := 0.0
				for i := int(at / tick); i <= int((at+0.15)/tick); i++ {
					most = max(most, pulse[i])
				}
				on, off, beats = on+most, off+pulse[int((at+beat/2+0.1)/tick)], beats+1
			}
			on, off = on/float64(beats), off/float64(beats)
			t.Logf("pulse %.2f on the beat, %.2f between two beats", on, off)
			if on < 0.5 || off > 0.5*on {
				t.Errorf("pulse %.2f on the beat and %.2f between two beats", on, off)
			}
		})
	}

	// pulse = 0 has to make a visible difference.
	r := readBands(t, "house")
	loud, mute := load(t, nil), load(t, map[string]string{"pulse": "0"})
	differs := 0
	for _, bands := range r.bands {
		if loud.tick(bands, 26, 100, tick) != mute.tick(bands, 26, 100, tick) {
			differs++
		}
	}
	if differs < len(r.bands)/3 {
		t.Errorf("pulse = 0 only changes %d of %d frames", differs, len(r.bands))
	}
}
