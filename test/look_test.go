package test

import (
	"bytes"
	"compress/gzip"
	"encoding/base64"
	"encoding/json"
	"flag"
	"fmt"
	"image/color"
	"image/png"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
)

// These write pictures and recordings to look at, instead of checking
// anything. Each needs its flag.
var (
	shots  = flag.String("shots", "", "write PNGs of a few frames to this directory")
	themes = flag.String("themes", "", "write a PNG of each theme to this directory")
	record = flag.String("record", "", "write recordings of a few tracks to this JSON file")
	bands  = flag.String("bands", "", "with -record: a directory of band files written by the probe")
	cuts   = flag.String("cuts", "", "with -bands: the parts of them to record, as name@from-to,...")
)

// With -shots=dir this writes PNGs of a few frames, to check the picture
// without cliamp.
func TestShots(t *testing.T) {
	t.Parallel()
	if *shots == "" {
		t.Skip("no -shots directory")
	}
	if err := os.MkdirAll(*shots, 0o755); err != nil {
		t.Fatal(err)
	}
	for _, shot := range []struct {
		scene      string
		cols, rows int
		at         []float64 // seconds into the scene
	}{
		{"music", 140, 40, []float64{2, 4.2, 6, 8.75, 11.1, 14}},
		{"music", 76, 7, []float64{4.2, 8.75}},
		{"music", 100, 14, []float64{4.2, 8.75}},
		{"drop", 140, 40, []float64{6.2, 6.6, 7.5, 9}},
	} {
		h := load(t, nil)
		next := 0
		for i, s := range scenes()[shot.scene] {
			h.status = s.status
			out := h.tick(s.bands, shot.rows, shot.cols, tick)
			if next < len(shot.at) && float64(i)*tick >= shot.at[next] {
				name := fmt.Sprintf("%s-%dx%d-%04.1f.png", shot.scene, shot.cols, shot.rows, shot.at[next])
				file, err := os.Create(filepath.Join(*shots, name))
				if err != nil {
					t.Fatal(err)
				}
				if err := png.Encode(file, picture(out, shot.rows, shot.cols, black)); err != nil {
					t.Fatal(err)
				}
				file.Close()
				t.Logf("%s: %+v", name, h.swimmer())
				next++
			}
		}
	}
}

// With -themes=dir this writes the theme screenshots of the README.
func TestGallery(t *testing.T) {
	t.Parallel()
	if *themes == "" {
		t.Skip("no -themes directory")
	}
	if err := os.MkdirAll(*themes, 0o755); err != nil {
		t.Fatal(err)
	}
	const rows, cols = 30, 90
	for _, th := range themeList {
		h := load(t, map[string]string{"theme": th.name})
		out := ""
		for i, s := range scenes()["music"] {
			if float64(i)*tick > 8.6 {
				break
			}
			out = h.tick(s.bands, rows, cols, tick)
		}
		file, err := os.Create(filepath.Join(*themes, th.name+".png"))
		if err != nil {
			t.Fatal(err)
		}
		if err := png.Encode(file, picture(out, rows, cols, rgb(t, th.back))); err != nil {
			t.Fatal(err)
		}
		file.Close()
	}
}

// A recording of a track, to play it back in a browser. Frames holds three
// bytes per cell: its dots, and its foreground and background as indexes
// into fg and bg. Each frame is XORed with the one before, which packs much
// better, then it is all gzipped and in base64.
type recorded struct {
	Name   string   `json:"name"`
	About  string   `json:"about"`
	Cols   int      `json:"cols"`
	Rows   int      `json:"rows"`
	Count  int      `json:"count"`
	FG     []string `json:"fg"`
	BG     []string `json:"bg"`
	Frames string   `json:"frames"`
	// Per frame: 1 for a stroke, 2 kick, 4 snare, 8 hi-hat, 16 bloom.
	Events []int `json:"events"`
}

// With -record=file this plays a few tracks into the plugin and writes every
// frame.
func TestRecord(t *testing.T) {
	t.Parallel()
	if *record == "" {
		t.Skip("no -record file")
	}
	const rows, cols, secs = 34, 110, 24.0
	var all []recorded
	type tune struct {
		name, about string
		steps       []step
		warm        int // steps that are played but not recorded
	}
	tunes := []tune{
		{"lofi", "lo-fi, 75 BPM, soft drums", track(t, "lofi", secs), 0},
		{"house", "house, 128 BPM", track(t, "house", secs), 0},
		{"dnb", "drum and bass, 174 BPM", track(t, "dnb", secs), 0},
		{"drop", "quiet, then a drop at 8 s", run(part{8, "playing", 0.25}, part{16, "playing", 1}), 0},
		{"breaks", "pause, stop and silence", scenes()["breaks"], 0},
	}
	for _, c := range strings.Split(*cuts, ",") {
		if *bands == "" || c == "" {
			break
		}
		name, span, _ := strings.Cut(c, "@")
		a, b, _ := strings.Cut(span, "-")
		from, _ := strconv.ParseFloat(a, 64)
		to, _ := strconv.ParseFloat(b, 64)
		r := readBandFile(t, filepath.Join(*bands, name+".txt"))
		// Ten seconds before the part warm the plugin up. They are played
		// but not recorded.
		var steps []step
		for i := max(0, int((from-10)/tick)); i < int(to/tick) && i < len(r.bands); i++ {
			steps = append(steps, step{status: "playing", bands: r.bands[i]})
		}
		warm := int(from/tick) - max(0, int((from-10)/tick))
		tunes = append(tunes, tune{name, fmt.Sprintf("%s, %g to %g s", name, from, to), steps, warm})
	}
	for _, tr := range tunes {
		h := load(t, nil)
		rec := recorded{Name: tr.name, About: tr.about, Cols: cols, Rows: rows}
		fg, bg := map[color.RGBA]int{}, map[color.RGBA]int{}
		index := func(m map[color.RGBA]int, list *[]string, c color.RGBA) byte {
			i, ok := m[c]
			if !ok {
				i = len(*list)
				m[c] = i
				*list = append(*list, fmt.Sprintf("#%02x%02x%02x", c.R, c.G, c.B))
			}
			if i > 255 {
				t.Fatalf("%s: more than 256 colors", tr.name)
			}
			return byte(i)
		}
		var raw, prev []byte
		last := h.swimmer()
		lastHits := h.numbers("__hits", 3)
		for i, s := range tr.steps {
			h.status = s.status
			out := h.tick(s.bands, rows, cols, tick)
			if i < tr.warm {
				last, lastHits = h.swimmer(), h.numbers("__hits", 3)
				continue
			}
			var frame []byte
			for _, line := range parse(out, rows, cols, black) {
				for _, c := range line {
					frame = append(frame, c.dots, index(fg, &rec.FG, c.fg), index(bg, &rec.BG, c.bg))
				}
			}
			for i := range prev {
				raw = append(raw, frame[i]^prev[i])
			}
			if prev == nil {
				raw = append(raw, frame...)
			}
			prev = frame
			now, hits := h.swimmer(), h.numbers("__hits", 3)
			event := 0
			if now.strokeAt != last.strokeAt {
				event |= 1
			}
			for i, bit := range []int{2, 4, 8} {
				if hits[i] != lastHits[i] && (i != 2 || hits[i] > lastHits[i]) {
					event |= bit
				}
			}
			if h.numbers("__drop", 1)[0] > 0.5 {
				event |= 16
			}
			rec.Events = append(rec.Events, event)
			last, lastHits = now, hits
			rec.Count++
		}
		var packed bytes.Buffer
		zip, _ := gzip.NewWriterLevel(&packed, gzip.BestCompression)
		zip.Write(raw)
		zip.Close()
		rec.Frames = base64.StdEncoding.EncodeToString(packed.Bytes())
		t.Logf("%s: %d frames, %d colors, %d kB", tr.name, rec.Count, len(rec.FG)+len(rec.BG), packed.Len()/1000)
		all = append(all, rec)
	}
	data, err := json.Marshal(all)
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(*record, data, 0o644); err != nil {
		t.Fatal(err)
	}
}
