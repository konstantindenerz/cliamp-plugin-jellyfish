package test

import (
	"bufio"
	"flag"
	"fmt"
	"hash/fnv"
	"math"
	"os"
	"runtime"
	"slices"
	"strings"
	"testing"

	lua "github.com/yuin/gopher-lua"
)

var update = flag.Bool("update", false, "rewrite the golden frame hashes for this architecture")

// The frames are not bit-identical across architectures: arm64 fuses a
// multiply and an add, amd64 only does in some places, and a dot right on a
// cell boundary then lands in the next cell. The hashes were recorded on
// arm64, so TestFrames only runs there.
var golden = "testdata/frames_" + runtime.GOARCH + ".txt"

// Golden test: one hash per scene and panel size. Run with -update after a
// change that is meant to alter the picture.
func TestFrames(t *testing.T) {
	t.Parallel()
	want := map[string]string{}
	if _, err := os.Stat(golden); err != nil && !*update {
		t.Skipf("no golden frames for %s", runtime.GOARCH)
	}
	if file, err := os.Open(golden); err == nil {
		lines := bufio.NewScanner(file)
		for lines.Scan() {
			if key, hash, ok := strings.Cut(lines.Text(), ": "); ok {
				want[key] = hash
			}
		}
		file.Close()
	}
	var names []string
	for name := range scenes() {
		names = append(names, name)
	}
	slices.Sort(names)

	sizes := []struct{ cols, rows int }{{13, 3}, {40, 1}, {76, 7}, {140, 40}}
	got := make([]string, len(names)*len(sizes))
	t.Run("scenes", func(t *testing.T) {
		for n, name := range names {
			for k, size := range sizes {
				t.Run(fmt.Sprintf("%s %dx%d", name, size.cols, size.rows), func(t *testing.T) {
					t.Parallel()
					h := load(t, nil)
					sum := fnv.New64a()
					for _, s := range scenes()[name] {
						h.status = s.status
						sum.Write([]byte(h.tick(s.bands, size.rows, size.cols, tick)))
						sum.Write([]byte{0})
					}
					got[n*len(sizes)+k] = fmt.Sprintf("%016x", sum.Sum64())
				})
			}
		}
	})
	var recorded strings.Builder
	for n, name := range names {
		for k, size := range sizes {
			key, hash := fmt.Sprintf("%s %dx%d", name, size.cols, size.rows), got[n*len(sizes)+k]
			fmt.Fprintf(&recorded, "%s: %s\n", key, hash)
			if !*update && hash != want[key] {
				t.Errorf("%s: hash %s, want %s", key, hash, want[key])
			}
		}
	}
	if *update {
		if err := os.WriteFile(golden, []byte(recorded.String()), 0o644); err != nil {
			t.Fatal(err)
		}
	}
}

// With music the jelly swims up, and the camera keeps it in view.
func TestSwimsUp(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	for i := range 400 {
		h.tick(music(128, float64(i)*tick, 1), 30, 100, tick)
	}
	if y := h.swimmer().y; y > -5 {
		t.Errorf("the jelly rose %.2f bell radii in 20 s", -y)
	}
	x, y := h.numbers("__offset", 2)[0], h.numbers("__offset", 2)[1]
	if math.Abs(x) > 1 || math.Abs(y) > 0.6 {
		t.Errorf("the jelly is %.2f, %.2f bell radii off its place on the panel", x, y)
	}
}

// It swims in curves: to both sides and towards the camera and away, and
// still stays in view.
func TestSwimsInCurves(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	var lean, tip, near, far, off float64
	for i := range 1200 {
		h.tick(music(128, float64(i)*tick, 1), 40, 140, tick)
		v := h.numbers("__path", 6)
		lean = max(lean, math.Abs(v[3]))
		tip = max(tip, math.Abs(v[4]))
		near, far = max(near, v[2]), min(far, v[2])
		off = max(off, math.Abs(v[0]-v[5]))
	}
	t.Logf("lean %.2f, tip %.2f, z from %.2f to %.2f, %.2f off the middle", lean, tip, far, near, off)
	if lean < 0.4 || tip < 0.4 || near < 0.8 || far > -0.8 {
		t.Errorf("the path is too straight: lean %.2f, tip %.2f, z from %.2f to %.2f", lean, tip, far, near)
	}
	if off > 1.2 {
		t.Errorf("the jelly got %.2f bell radii off the middle", off)
	}
}

// Faster music, further up: it strokes more often and harder.
func TestFasterSongsSwimFaster(t *testing.T) {
	t.Parallel()
	tempos := []float64{85, 110, 125, 140, 165}
	speed := make([]float64, len(tempos))
	t.Run("tempos", func(t *testing.T) {
		for k, bpm := range tempos {
			t.Run(fmt.Sprint(bpm), func(t *testing.T) {
				t.Parallel()
				h := blind(t, nil)
				var from float64
				for i := range 800 {
					h.tick(music(bpm, float64(i)*tick, 1), 12, 60, tick)
					if i == 200 {
						from = h.swimmer().y
					}
				}
				// Up is -y.
				speed[k] = (from - h.swimmer().y) / 30
			})
		}
	})
	for k, bpm := range tempos {
		t.Logf("%.0f BPM: %.2f bell radii/s", bpm, speed[k])
		if k > 0 && speed[k] <= speed[k-1]*1.05 {
			t.Errorf("%.0f BPM swims at %.2f bell radii/s, not faster than %.2f", bpm, speed[k], speed[k-1])
		}
	}
}

// To fast music it strokes on every beat, but it picks a new direction no
// more often than every two seconds, or it would wag from side to side.
func TestSteersCalmly(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	var at []float64
	last := h.numbers("__aim", 2)[0]
	for i := range 800 {
		h.tick(music(165, float64(i)*tick, 1), 12, 60, tick)
		if aim := h.numbers("__aim", 2)[0]; aim != last {
			at = append(at, h.clock)
			last = aim
		}
	}
	for i := 1; i < len(at); i++ {
		if at[i]-at[i-1] < 2 {
			t.Errorf("new directions at %.2f and %.2f s", at[i-1], at[i])
		}
	}
	if len(at) < 8 {
		t.Errorf("only %d new directions in 40 s", len(at))
	}
}

// Before it trusts the beat it strokes on the kicks, and it takes its time
// for each of them instead of the short squeeze of a fast beat.
func TestStrokesWithoutABeat(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	last, checked := h.swimmer().strokeAt, 0
	for i := range 200 {
		h.tick(music(160, float64(i)*tick, 1), 12, 60, tick)
		now := h.swimmer()
		if now.strokeAt != last {
			last = now.strokeAt
			if v := h.numbers("__contract", 2); v[1] < 0.5 {
				checked++
				if v[0] < 0.29 {
					t.Errorf("a stroke at %.2f s contracts in %.2f s, without a beat", h.clock, v[0])
				}
			}
		}
	}
	if checked == 0 {
		t.Error("no stroke before the beat was found")
	}
}

// In silence it stops swimming and sinks a little.
func TestRestsInSilence(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	for i := range 200 {
		h.tick(music(128, float64(i)*tick, 1), 12, 60, tick)
	}
	for range 40 {
		h.tick([10]float64{}, 12, 60, tick)
	}
	before := h.swimmer()
	for range 200 {
		h.tick([10]float64{}, 12, 60, tick)
	}
	if after := h.swimmer(); after.strokeAt != before.strokeAt || after.y <= before.y {
		t.Errorf("in silence: %+v, before %+v", after, before)
	}
}

// In silence the bell stops pulsing too. It used to pulse on at the old
// tempo for eight seconds.
func TestNoPulseInSilence(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	for i := range 400 {
		h.tick(music(128, float64(i)*tick, 1), 12, 60, tick)
	}
	for i := range 200 {
		h.tick([10]float64{}, 12, 60, tick)
		if pulse := h.numbers("__thump", 1)[0]; i >= 20 && pulse > 0.05 {
			t.Fatalf("a pulse of %.2f, %.2f s into the silence", pulse, float64(i+1)*tick)
		}
	}
}

// A drop just before the sound stops: the strokes it still owes are
// forgotten. It used to push off once more, eight seconds into the silence.
func TestDropEndsInSilence(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	bloom := 0.0
	last := h.swimmer().strokeAt
	for i, s := range run(part{12, "playing", 0.25}, part{0.3, "playing", 1}, part{15, "playing", 0}) {
		h.tick(s.bands, 12, 60, tick)
		bloom = max(bloom, h.numbers("__drop", 1)[0])
		now := h.swimmer().strokeAt
		if quiet := float64(i)*tick - 12.3; now != last && quiet > 1 {
			t.Errorf("a stroke %.2f s into the silence", quiet)
		}
		last = now
	}
	if bloom < 0.9 {
		t.Errorf("no drop to begin with: the bloom only reached %.2f", bloom)
	}
}

// After a stop or a few seconds of silence the next track is read like the
// first one. Lo-fi after techno used to swim at twice its tempo for twenty
// seconds, until the highs of the techno had left the averages.
func TestNewTrack(t *testing.T) {
	t.Parallel()
	for _, gap := range []part{{4, "playing", 0}, {1, "stopped", 0}} {
		t.Run(gap.status, func(t *testing.T) {
			t.Parallel()
			h := blind(t, nil)
			techno, lofi := readBands(t, "techno"), readBands(t, "lofi")
			for i := range 600 {
				h.tick(techno.bands[i%len(techno.bands)], 3, 20, tick)
			}
			h.status = gap.status
			for range int(gap.secs / tick) {
				h.tick([10]float64{}, 3, 20, tick)
			}
			h.status = "playing"
			for i := range 200 {
				h.tick(lofi.bands[i%len(lofi.bands)], 3, 20, tick)
			}
			want := fold(60/lofi.bpm, true)
			if now := h.swimmer(); math.Abs(now.beat-want) > 0.04*want || now.confidence < 0.5 {
				t.Errorf("ten seconds into the lo-fi: beat %.2f s, confidence %.2f; want %.2f s", now.beat, now.confidence, want)
			}
		})
	}
}

// A hiccup of the terminal: no frame for 0.7 s while the music plays on.
// The jelly is still on the beat afterwards. It used to stroke between the
// beats for a few seconds.
func TestKeepsTheBeatThroughAStall(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	beat := 60.0 / 128
	sec := 0.0
	for ; sec < 20; sec += tick {
		h.tick(music(128, sec, 1), 12, 60, tick)
	}
	sec, h.clock = sec+0.7, h.clock+0.7
	strokes := 0
	last := h.swimmer().strokeAt
	for end := sec + 4; sec < end; sec += tick {
		h.tick(music(128, sec, 1), 12, 60, tick)
		if now := h.swimmer().strokeAt; now != last {
			last = now
			strokes++
			if off := math.Mod(sec, beat); off > 0.1 && off < beat-0.1 {
				t.Errorf("a stroke %.2f s after the stall is %.2f s off the beat", sec-20.7, min(off, beat-off))
			}
		}
	}
	if strokes < 6 {
		t.Errorf("%d strokes in the 4 s after the stall", strokes)
	}
}

func TestRestart(t *testing.T) {
	t.Parallel()
	used, fresh := load(t, nil), load(t, nil)
	for i := range 300 {
		used.tick(music(150, float64(i)*tick, 1), 12, 60, tick)
	}
	used.restart(12, 60)
	for i := range 240 {
		bands := music(128, float64(i)*tick, 1)
		a, b := used.tick(bands, 12, 60, tick), fresh.tick(bands, 12, 60, tick)
		if a != b {
			t.Fatalf("tick %d after init: %+v, a fresh plugin has %+v", i, used.swimmer(), fresh.swimmer())
		}
	}
}

func TestPauseAndStop(t *testing.T) {
	t.Parallel()
	h := load(t, nil)
	play := func(secs float64) {
		for i := 0; float64(i)*tick < secs; i++ {
			h.tick(music(128, h.clock, 1), 12, 60, tick)
		}
	}
	play(4)

	// In a pause nobody strokes. The jelly slows down to a stop within a
	// second, getting slower from frame to frame, then the picture stands
	// still. cliamp holds the frame number and renders every 50 ms while
	// the bands fall, then every 1.5 s, or every 200 ms while something
	// else is going on.
	h.status = "paused"
	before := h.swimmer()
	var moves []float64
	y := before.y
	for range 20 {
		h.tick([10]float64{}, 12, 60, tick)
		now := h.swimmer().y
		moves = append(moves, math.Abs(now-y))
		y = now
	}
	if moves[0] == 0 || moves[len(moves)-1] != 0 || moves[12] >= moves[2] {
		t.Errorf("moves in the first second of a pause: %.4f", moves)
	}
	for _, every := range []float64{0.2, 1.5} {
		still := h.tick([10]float64{}, 12, 60, every)
		for range 5 {
			if h.tick([10]float64{}, 12, 60, every) != still {
				t.Fatalf("the picture moves in a pause with frames every %.1f s", every)
			}
		}
	}
	if now := h.swimmer(); now.strokeAt != before.strokeAt {
		t.Error("a stroke in the pause")
	}

	// Playing again, it moves again.
	h.status = "playing"
	paused := h.tick(music(128, h.clock, 1), 12, 60, tick)
	if h.tick(music(128, h.clock, 1), 12, 60, tick) == paused {
		t.Error("the picture stands still after the pause")
	}

	// A stop holds the picture.
	h.status = "playing"
	play(3)
	h.status = "stopped"
	still := h.tick([10]float64{}, 12, 60, tick)
	for range 5 {
		if h.tick([10]float64{}, 12, 60, tick) != still {
			t.Fatal("the frame changes while stopped")
		}
	}
}

// Slow draws lower the level of detail, fast ones bring it back.
func TestLevelOfDetail(t *testing.T) {
	t.Parallel()
	h := load(t, nil)
	h.cost = 0.035
	for i := range 40 {
		checkFrame(t, h.tick(music(128, float64(i)*tick, 1), 40, 140, tick), 40, 140)
	}
	if lod := h.numbers("__lod", 1)[0]; lod != 4 {
		t.Errorf("level of detail %v after slow draws, want 4", lod)
	}
	h.cost = 0
	for i := range 40 {
		checkFrame(t, h.tick(music(128, float64(40+i)*tick, 1), 40, 140, tick), 40, 140)
	}
	if lod := h.numbers("__lod", 1)[0]; lod != 1 {
		t.Errorf("level of detail %v after fast draws, want 1", lod)
	}
}

// A big panel never draws fast enough for the quick way back. There the
// detail comes back step by step while the draws are not slow. If full detail
// is what makes them slow, it tries that less and less often.
func TestLevelOfDetailOnABigPanel(t *testing.T) {
	t.Parallel()
	h := load(t, nil)
	lod := func() float64 { return h.numbers("__lod", 1)[0] }
	h.cost = 0.035
	for i := range 10 {
		h.tick(music(128, float64(i)*tick, 1), 3, 20, tick)
	}
	if lod() != 4 {
		t.Fatalf("level of detail %v after slow draws, want 4", lod())
	}
	h.cost = 0.018
	for i := range 200 {
		h.tick(music(128, float64(10+i)*tick, 1), 3, 20, tick)
	}
	if lod() != 1 {
		t.Errorf("level of detail %v after 200 draws of 18 ms, want 1", lod())
	}

	// Half a minute on a terminal that is only slow at full detail.
	changes, last := 0, lod()
	for i := range 600 {
		h.cost = 0.02
		if last == 1 {
			h.cost = 0.035
		}
		h.tick(music(128, float64(210+i)*tick, 1), 3, 20, tick)
		if now := lod(); now != last {
			changes, last = changes+1, now
		}
	}
	t.Logf("%d changes of the level in half a minute", changes)
	if changes > 10 {
		t.Errorf("the level of detail changed %d times in half a minute", changes)
	}
}

// Bands that are not numbers cliamp should ever send don't break the picture.
func TestOddBands(t *testing.T) {
	t.Parallel()
	h := load(t, nil)
	odd := [][10]float64{{math.NaN(), 1, 0.5}, {math.Inf(1), math.Inf(-1)}, {-3, 7, 0.2}}
	for i := range 200 {
		bands := music(128, float64(i)*tick, 1)
		if i%10 == 5 {
			bands = odd[i/10%len(odd)]
		}
		checkFrame(t, h.tick(bands, 12, 60, tick), 12, 60)
	}
	if v := h.swimmer(); math.IsNaN(v.y) || math.IsNaN(v.squeeze) {
		t.Fatalf("%+v", v)
	}
}

// A drop makes the jelly bloom and push off a few times in a row.
func TestDropBlooms(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	var at []float64
	bloom := 0.0
	last := h.swimmer().strokeAt
	for i, s := range scenes()["drop"] {
		h.status = s.status
		h.tick(s.bands, 12, 60, tick)
		if now := h.swimmer().strokeAt; now != last && float64(i)*tick > 5.9 {
			at = append(at, h.clock)
		}
		last = h.swimmer().strokeAt
		if float64(i)*tick < 5.9 && h.numbers("__drop", 1)[0] > 0 {
			t.Fatalf("bloom at %.2f s, before the drop", h.clock)
		}
		if float64(i)*tick > 5.9 && float64(i)*tick < 8 {
			bloom = max(bloom, h.numbers("__drop", 1)[0])
		}
	}
	if bloom < 0.9 {
		t.Errorf("bloom only reaches %.2f", bloom)
	}
	if len(at) < 3 || at[2]-at[0] > 1.2 {
		t.Errorf("strokes after the drop at %.2f", at)
	}
}

// Music that comes back after a quieter part blooms too, also when it isn't
// a jump: a chorus after a verse, the beat after a break. The bloom lasts.
func TestLiftBlooms(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name  string
		parts []part
		at    float64 // s when the music comes back
	}{
		{"chorus", []part{{30, "playing", 0.6}, {8, "playing", 1}}, 30},
		{"break", []part{{10, "playing", 1}, {3, "playing", 0.35}, {8, "playing", 1}}, 13},
		{"silent break", []part{{10, "playing", 1}, {2, "playing", 0}, {8, "playing", 1}}, 12},
		{"break into silence", []part{{10, "playing", 1}, {3, "playing", 0.35}, {0.5, "playing", 0}, {8, "playing", 1}}, 13.5},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			h := blind(t, nil)
			first, long := -1.0, 0.0
			for i, s := range run(tc.parts...) {
				h.tick(s.bands, 12, 60, tick)
				sec := float64(i) * tick
				if drop := h.numbers("__drop", 1)[0]; drop > 0.3 {
					if first < 0 {
						first = sec
					}
					long = sec - first
				}
			}
			if first < tc.at || first > tc.at+2 {
				t.Errorf("bloom at %.2f s, the music came back at %.0f s", first, tc.at)
			}
			if long < 2 {
				t.Errorf("bloom lasted %.2f s", long)
			}
		})
	}
}

// On a drop the bell spins once around its axis, within two seconds, and
// then turns no further than before.
func TestDropSpins(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	most, end := 0.0, -1.0
	for i, s := range run(part{6, "playing", 0.25}, part{6, "playing", 1}) {
		h.tick(s.bands, 12, 60, tick)
		twirl, sec := h.numbers("__aim", 2)[1], float64(i)*tick
		if sec < 5.9 && twirl != 0 {
			t.Fatalf("it spins at %.2f s, before the drop", sec)
		}
		most = max(most, twirl)
		if sec > 6 && twirl == 0 && end < 0 && most > 0 {
			end = sec
		}
	}
	t.Logf("turned up to %.2f rad, done at %.2f s", most, end)
	if most < 2*math.Pi-0.3 || end < 0 || end > 8 {
		t.Errorf("turned up to %.2f rad, done at %.2f s", most, end)
	}
}

// After a drop it strokes on the beat, three full strokes in a row, not in
// between the beats.
func TestDropStrokesOnTheBeat(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	beat := 60.0 / 128
	var at []float64
	last := h.swimmer().strokeAt
	for i, s := range run(part{6, "playing", 0.25}, part{4, "playing", 1}) {
		h.tick(s.bands, 12, 60, tick)
		sec := float64(i) * tick
		if now := h.swimmer().strokeAt; now != last {
			last = now
			if sec > 5.9 && sec < 8 {
				at = append(at, sec)
			}
		}
	}
	t.Logf("strokes after the drop at %.2f", at)
	if len(at) < 3 {
		t.Fatalf("strokes after the drop at %.2f", at)
	}
	for _, sec := range at {
		off := math.Mod(sec, beat)
		if off > 0.1 && off < beat-0.1 {
			t.Errorf("a stroke at %.2f s is %.2f s off the beat", sec, min(off, beat-off))
		}
	}
}

// In a bloom the lines of the bell stand out from the glow behind them at
// least as much as outside of one: it must not turn into a patch of green.
func TestBloomKeepsTheLines(t *testing.T) {
	t.Parallel()
	h := load(t, nil)
	var gap [2]float64
	var n [2]int
	for i, s := range run(part{6, "playing", 0.25}, part{8, "playing", 1}) {
		out := h.tick(s.bands, 40, 140, tick)
		if i < 100 {
			continue
		}
		k := 0
		if h.numbers("__drop", 1)[0] > 0.3 {
			k = 1
		}
		for _, row := range parse(out, 40, 140, black) {
			for _, c := range row {
				if c.dots != 0 && c.bg != black {
					gap[k] += math.Abs(luminance(c.fg) - luminance(c.bg))
					n[k]++
				}
			}
		}
	}
	outside, inside := gap[0]/float64(n[0]), gap[1]/float64(n[1])
	t.Logf("lines against the glow: %.1f outside a bloom, %.1f in one", outside, inside)
	if n[0] < 1000 || n[1] < 1000 || inside < outside {
		t.Errorf("lines against the glow: %.1f outside a bloom (%d cells), %.1f in one (%d cells)", outside, n[0], inside, n[1])
	}
}

// Seen from the side the rings of the bell are thin and add little glow.
// The glass must not go dark then.
func TestSideViewKeepsItsGlow(t *testing.T) {
	t.Parallel()
	glow := func(tip float64) float64 {
		h := load(t, nil)
		sum := 0.0
		for i := range 200 {
			if err := h.L.CallByParam(lua.P{Fn: h.L.GetGlobal("__tip"), Protect: true}, lua.LNumber(tip)); err != nil {
				t.Fatal(err)
			}
			out := h.tick(music(100, float64(i)*tick, 1), 40, 140, tick)
			if i < 80 {
				continue
			}
			for _, row := range parse(out, 40, 140, black) {
				for _, c := range row {
					sum += luminance(c.bg)
				}
			}
		}
		return sum
	}
	usual, side := glow(0), glow(0.32)
	t.Logf("glow from the side: %.0f%% of the usual", 100*side/usual)
	if side < 0.6*usual {
		t.Errorf("glow from the side is %.0f%% of the usual", 100*side/usual)
	}
}

// A kick makes the bell clearly brighter.
func TestKicksShow(t *testing.T) {
	t.Parallel()
	h := load(t, nil)
	light := func(out string) float64 {
		sum := 0.0
		for _, row := range parse(out, 40, 140, black) {
			for _, c := range row {
				if c.dots != 0 {
					sum += float64(c.fg.R) + float64(c.fg.G) + float64(c.fg.B)
				}
			}
		}
		return sum
	}
	// The frame before each kick was found against the one after it.
	var frames []string
	var kicks []int
	last := h.swimmer().lastKick
	for i := range 400 {
		frames = append(frames, h.tick(music(100, float64(i)*tick, 1), 40, 140, tick))
		if kick := h.swimmer().lastKick; kick != last {
			last = kick
			if i > 100 && i < 399 {
				kicks = append(kicks, i)
			}
		}
	}
	var before, after float64
	for _, i := range kicks {
		before, after = before+light(frames[i-1]), after+light(frames[i+1])
	}
	t.Logf("%d kicks: %.0f before, %.0f after", len(kicks), before/float64(len(kicks)), after/float64(len(kicks)))
	if len(kicks) < 20 || after < 1.08*before {
		t.Errorf("%d kicks brighten the picture from %.0f to %.0f", len(kicks), before, after)
	}
}

// Older cliamp ticks every 16 ms with --visualizer-60fps. The plugin should
// still draw at most once per 40 ms and find the same kicks.
func TestFastTicks(t *testing.T) {
	t.Parallel()
	run := func(dt float64) (kicks, draws int) {
		h := load(t, nil)
		last, lastKick := "", 0.0
		for i := 0; float64(i)*dt < 20; i++ {
			out := h.tick(music(128, float64(i)*dt, 1), 12, 60, dt)
			if out != last {
				draws++
			}
			last = out
			if at := h.swimmer().lastKick; at != lastKick && at > 0 {
				kicks++
			}
			lastKick = h.swimmer().lastKick
		}
		return kicks, draws
	}
	kicks, _ := run(tick)
	fast, draws := run(0.016)
	if draws > 20/0.04+2 {
		t.Errorf("%d draws in 20 s, want at most one per 40 ms", draws)
	}
	if fast < kicks-2 || fast > kicks+2 {
		t.Errorf("%d kicks at 16 ms ticks, %d at 50 ms", fast, kicks)
	}
}

// Five minutes of music: no NaN anywhere, the tentacles stay on their jelly
// and the tempo stays locked.
func TestLongRun(t *testing.T) {
	t.Parallel()
	h := blind(t, nil)
	for i := range 6000 {
		h.tick(music(128, float64(i)*tick, 1), 3, 20, tick)
		if i%500 == 0 {
			lo, hi := h.numbers("__ropes", 2)[0], h.numbers("__ropes", 2)[1]
			if !(lo > -5 && hi < 5) {
				t.Fatalf("tick %d: a tentacle reaches from %.2f to %.2f bell radii", i, lo, hi)
			}
		}
	}
	state := h.swimmer()
	for _, v := range []float64{state.beat, state.confidence, state.y, state.squeeze} {
		if math.IsNaN(v) || math.IsInf(v, 0) {
			t.Fatalf("%+v", state)
		}
	}
	if state.confidence != 1 {
		t.Fatalf("after five minutes: %+v", state)
	}
	h.see(true)
	for i := range 20 {
		checkFrame(t, h.tick(music(128, float64(6000+i)*tick, 1), 3, 20, tick), 3, 20)
	}
}

// cliamp gives render 50 ms. A full-screen frame should stay well below that,
// also on a big screen.
func BenchmarkFullScreen(b *testing.B) {
	for _, size := range []struct{ cols, rows int }{{140, 40}, {300, 90}} {
		b.Run(fmt.Sprintf("%dx%d", size.cols, size.rows), func(b *testing.B) {
			h := load(b, nil)
			for i := range 200 {
				h.tick(music(128, float64(i)*tick, 1), size.rows, size.cols, tick)
			}
			b.ResetTimer()
			for i := range b.N {
				h.tick(music(128, float64(200+i)*tick, 1), size.rows, size.cols, tick)
			}
		})
	}
}
