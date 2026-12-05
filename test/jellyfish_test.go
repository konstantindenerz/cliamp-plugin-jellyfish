// Package test runs jellyfish.lua in gopher-lua, the Lua VM of cliamp,
// against fakes of the plugin and cliamp tables.
package test

import (
	"context"
	"fmt"
	"image"
	"image/color"
	"math"
	"os"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	lua "github.com/yuin/gopher-lua"
)

const (
	source = "../jellyfish.lua"
	tick   = 0.05 // seconds per cliamp tick
)

// peek is appended to the plugin source so the tests can read its locals.
const peek = `
function __peek() return s.kick_at, s.beat, s.confidence, s.hero.stroke_at, s.hero.y, s.hero.c end
function __hits() return s.kick_at, s.snare_at, s.hat_count end
function __thump() return s.thump end
function __drop() return s.drop end
function __aim() return s.hero.aim_heading, s.hero.twirl end
function __tip(t) s.hero.tip, s.hero.aim_tip = t, t end
function __contract() return s.hero.contract, s.confidence end
function __offset() return s.hero.x - s.cam_x, s.hero.y - s.cam_y end
function __lod() return lod end
local drawn = draw
function __blind(on) draw = on and function() return "" end or drawn end
function __path() return s.hero.x, s.hero.y, s.hero.z, s.hero.heading, s.hero.tip, s.cam_x end
function __ropes()
	local lo, hi = 0, 0
	for _, j in ipairs({ s.hero, unpack(s.company) }) do
		for _, list in ipairs({ j.tentacles, j.arms }) do
			for _, r in ipairs(list) do
				for i = 1, r.n do
					for _, v in ipairs({ r.x[i] - j.x, r.y[i] - j.y, r.z[i] }) do
						if v ~= v then return 0 / 0, 0 / 0 end
						lo, hi = math.min(lo, v), math.max(hi, v)
					end
				end
			end
		end
	end
	return lo, hi
end
`

// host is a fake cliamp: a sandboxed VM with the plugin loaded.
type host struct {
	t      testing.TB
	L      *lua.LState
	meta   *lua.LTable // argument of plugin.register
	plugin *lua.LTable // and what it returned
	clock  float64     // os.clock, in seconds
	cost   float64     // added to the clock by each call of os.clock, to make a render slow
	status string      // cliamp.player.state
	frame  int

	keys     map[string]*lua.LFunction // p:bind callbacks by key
	about    map[string]string         // and their descriptions
	commands map[string]*lua.LFunction // p:command handlers by name
	store    map[string]lua.LValue     // cliamp.store; survives a restart
	said     []string                  // cliamp.message calls
	warned   []string                  // cliamp.log.warn calls
}

// load starts the plugin with an empty store. config is its section of
// config.toml.
func load(t testing.TB, config map[string]string) *host {
	t.Helper()
	return start(t, config, map[string]lua.LValue{}, nil)
}

// blind is load with the drawing switched off, for the tests that only read
// the state. Most of a tick is drawing, so they run five times faster.
func blind(t testing.TB, config map[string]string) *host {
	t.Helper()
	h := load(t, config)
	h.see(false)
	return h
}

// see switches the drawing on or off. Without it render returns "".
func (h *host) see(on bool) {
	h.t.Helper()
	if err := h.L.CallByParam(lua.P{Fn: h.L.GetGlobal("__blind"), Protect: true}, lua.LBool(!on)); err != nil {
		h.t.Fatal(err)
	}
}

// start loads the plugin the way cliamp does on startup. store is what
// earlier runs left behind, taken are the keys cliamp reserves for itself.
func start(t testing.TB, config map[string]string, store map[string]lua.LValue, taken []string) *host {
	t.Helper()
	src, err := os.ReadFile(source)
	if err != nil {
		t.Fatal(err)
	}
	h := &host{
		t: t, L: lua.NewState(), status: "playing", store: store,
		keys: map[string]*lua.LFunction{}, about: map[string]string{}, commands: map[string]*lua.LFunction{},
	}
	t.Cleanup(h.L.Close)
	L := h.L

	// The same sandbox as luaplugin/sandbox.go in cliamp v2.5.0, without its
	// limits on string sizes.
	for _, name := range []string{
		"dofile", "loadfile", "load", "loadstring", "require", "module", "_printregs", "collectgarbage",
		"package", "debug", "io", "channel",
	} {
		L.SetGlobal(name, lua.LNil)
	}
	L.SetGlobal("print", L.NewFunction(func(*lua.LState) int { return 0 }))
	system := L.NewTable()
	for _, name := range []string{"date", "difftime", "getenv", "time"} {
		system.RawSetString(name, L.GetGlobal("os").(*lua.LTable).RawGetString(name))
	}
	L.SetGlobal("os", system)
	system.RawSetString("clock", L.NewFunction(func(L *lua.LState) int {
		h.clock += h.cost
		L.Push(lua.LNumber(h.clock))
		return 1
	}))

	player := L.NewTable()
	player.RawSetString("state", L.NewFunction(func(L *lua.LState) int {
		L.Push(lua.LString(h.status))
		return 1
	}))
	kept := L.NewTable()
	kept.RawSetString("get", L.NewFunction(func(L *lua.LState) int {
		if v, ok := h.store[L.CheckString(1)]; ok {
			L.Push(v)
		} else {
			L.Push(lua.LNil)
		}
		return 1
	}))
	kept.RawSetString("set", L.NewFunction(func(L *lua.LState) int {
		h.store[L.CheckString(1)] = L.Get(2)
		return 0
	}))
	kept.RawSetString("clear", L.NewFunction(func(*lua.LState) int {
		clear(h.store)
		return 0
	}))
	logs := L.NewTable()
	logs.RawSetString("warn", L.NewFunction(func(L *lua.LState) int {
		h.warned = append(h.warned, L.CheckString(1))
		return 0
	}))
	cliamp := L.NewTable()
	cliamp.RawSetString("player", player)
	cliamp.RawSetString("store", kept)
	cliamp.RawSetString("log", logs)
	cliamp.RawSetString("message", L.NewFunction(func(L *lua.LState) int {
		h.said = append(h.said, L.CheckString(1))
		return 0
	}))
	L.SetGlobal("cliamp", cliamp)

	register := L.NewTable()
	register.RawSetString("register", L.NewFunction(func(L *lua.LState) int {
		h.meta = L.CheckTable(1)
		h.plugin = L.NewTable()
		h.plugin.RawSetString("config", L.NewFunction(func(L *lua.LState) int {
			if value, ok := config[L.CheckString(2)]; ok {
				L.Push(lua.LString(value))
			} else {
				L.Push(lua.LNil)
			}
			return 1
		}))
		// p:bind(key, description, fn). Like cliamp it lowercases the key and
		// refuses reserved ones.
		h.plugin.RawSetString("bind", L.NewFunction(func(L *lua.LState) int {
			key := strings.ToLower(strings.TrimSpace(L.CheckString(2)))
			if slices.Contains(taken, key) {
				L.Push(lua.LFalse)
				L.Push(lua.LString("key reserved by cliamp: " + key))
				return 2
			}
			h.keys[key], h.about[key] = L.CheckFunction(4), L.CheckString(3)
			L.Push(lua.LTrue)
			return 1
		}))
		h.plugin.RawSetString("command", L.NewFunction(func(L *lua.LState) int {
			h.commands[L.CheckString(2)] = L.CheckFunction(3)
			return 0
		}))
		L.Push(h.plugin)
		return 1
	}))
	L.SetGlobal("plugin", register)

	if err := L.DoString(string(src) + peek); err != nil {
		t.Fatalf("load: %v", err)
	}
	if h.plugin == nil {
		t.Fatal("plugin.register was not called")
	}
	return h
}

// draw calls render under a deadline, like cliamp does.
func (h *host) draw(bands [10]float64, rows, cols int) string {
	h.t.Helper()
	L := h.L
	levels := L.NewTable()
	for i, b := range bands {
		levels.RawSetInt(i+1, lua.LNumber(b))
	}
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	L.SetContext(ctx)
	defer L.RemoveContext()
	call := lua.P{Fn: h.plugin.RawGetString("render"), NRet: 1, Protect: true}
	if err := L.CallByParam(call, h.plugin, levels, lua.LNumber(h.frame), lua.LNumber(rows), lua.LNumber(cols)); err != nil {
		h.t.Fatalf("render: %v", err)
	}
	out, ok := L.Get(-1).(lua.LString)
	L.Pop(1)
	if !ok {
		h.t.Fatal("render did not return a string")
	}
	return string(out)
}

// tick advances the clock by dt and renders. Like in cliamp, the frame number
// goes up unless playback is paused.
func (h *host) tick(bands [10]float64, rows, cols int, dt float64) string {
	h.t.Helper()
	h.clock += dt
	if h.status != "paused" {
		h.frame++
	}
	return h.draw(bands, rows, cols)
}

// press triggers a key the plugin bound.
func (h *host) press(key string) {
	h.t.Helper()
	fn, ok := h.keys[key]
	if !ok {
		h.t.Fatalf("key %q is not bound; bound: %v", key, h.about)
	}
	if err := h.L.CallByParam(lua.P{Fn: fn, Protect: true}, lua.LString(key)); err != nil {
		h.t.Fatalf("key %q: %v", key, err)
	}
}

// call runs a command of the plugin, like `cliamp plugins call`.
func (h *host) call(name string, args ...string) string {
	h.t.Helper()
	fn, ok := h.commands[name]
	if !ok {
		h.t.Fatalf("no command %q", name)
	}
	list := h.L.NewTable()
	for _, arg := range args {
		list.Append(lua.LString(arg))
	}
	if err := h.L.CallByParam(lua.P{Fn: fn, NRet: 1, Protect: true}, list); err != nil {
		h.t.Fatalf("command %q: %v", name, err)
	}
	out := h.L.Get(-1)
	h.L.Pop(1)
	if out == lua.LNil {
		return ""
	}
	return out.String()
}

// restart calls init, as cliamp does when the visualizer is selected again.
func (h *host) restart(rows, cols int) {
	h.t.Helper()
	call := lua.P{Fn: h.plugin.RawGetString("init"), Protect: true}
	if err := h.L.CallByParam(call, h.plugin, lua.LNumber(rows), lua.LNumber(cols)); err != nil {
		h.t.Fatalf("init: %v", err)
	}
}

// leave calls destroy, as cliamp does when it switches to another visualizer.
func (h *host) leave() {
	h.t.Helper()
	call := lua.P{Fn: h.plugin.RawGetString("destroy"), Protect: true}
	if err := h.L.CallByParam(call, h.plugin); err != nil {
		h.t.Fatalf("destroy: %v", err)
	}
}

// numbers calls a Lua global that returns n numbers.
func (h *host) numbers(name string, n int) []float64 {
	h.t.Helper()
	L := h.L
	if err := L.CallByParam(lua.P{Fn: L.GetGlobal(name), NRet: n, Protect: true}); err != nil {
		h.t.Fatal(err)
	}
	values := make([]float64, n)
	for i := range values {
		values[i] = float64(L.Get(i - n).(lua.LNumber))
	}
	L.Pop(n)
	return values
}

// swimmer is what the tests read of the big jelly and the music.
type swimmer struct{ lastKick, beat, confidence, strokeAt, y, squeeze float64 }

func (h *host) swimmer() swimmer {
	h.t.Helper()
	v := h.numbers("__peek", 6)
	return swimmer{v[0], v[1], v[2], v[3], v[4], v[5]}
}

// music fakes the bands of a track at time sec: a kick on every beat, a snare
// on every other one, hats on the off-eighths. gain scales all of it.
func music(bpm, sec, gain float64) [10]float64 {
	beat := 60 / bpm
	since := func(period, offset float64) float64 { return math.Mod(sec-offset+100*period, period) }
	kick := math.Exp(-since(beat, 0) / 0.08)
	snare := math.Exp(-since(2*beat, beat) / 0.06)
	hat := math.Exp(-since(beat/2, beat/4) / 0.03)
	swing := 0.85 + 0.15*math.Sin(sec*0.3)
	tilt := 0.5 + 0.5*math.Sin(sec*0.11)
	var bands [10]float64
	for i := range bands {
		switch {
		case i < 3:
			bands[i] = 0.3 + 0.55*kick
		case i < 6:
			bands[i] = 0.25 + 0.5*snare
		default:
			bands[i] = 0.15 + 0.2*tilt + 0.45*hat
		}
		bands[i] = min(1, bands[i]*swing*gain)
	}
	return bands
}

// part of a scene: secs of playback in status, the fake music at gain.
type part struct {
	secs   float64
	status string
	gain   float64
}

type step struct {
	status string
	bands  [10]float64
}

// run turns the parts of a track into one step per cliamp tick.
func run(parts ...part) []step {
	var steps []step
	sec := 0.0
	for _, part := range parts {
		for end := sec + part.secs; sec < end-1e-9; sec += tick {
			s := step{status: part.status}
			if part.status == "playing" {
				s.bands = music(128, sec, part.gain)
			}
			steps = append(steps, s)
		}
	}
	return steps
}

// track replays a recording from testdata/bands, looped to secs.
func track(t testing.TB, name string, secs float64) []step {
	t.Helper()
	r := readBands(t, name)
	var steps []step
	for i := range int(secs / tick) {
		steps = append(steps, step{status: "playing", bands: r.bands[i%len(r.bands)]})
	}
	return steps
}

// scenes are short runs that together show every effect.
func scenes() map[string][]step {
	return map[string][]step{
		"silence": run(part{1, "playing", 0}),
		"music":   run(part{15, "playing", 1}),
		"drop":    run(part{6, "playing", 0.25}, part{6, "playing", 1}),
		"breaks": run(part{5, "playing", 1}, part{1.5, "paused", 0}, part{3, "playing", 1},
			part{1, "stopped", 0}, part{3, "playing", 1}, part{1.5, "playing", 0}, part{2, "playing", 1}),
	}
}

var colors = regexp.MustCompile(`\x1b\[[0-9;]*m`)

// checkFrame fails unless out is rows lines of cols Braille cells with nothing
// but color codes in between.
func checkFrame(t testing.TB, out string, rows, cols int) {
	t.Helper()
	lines := strings.Split(colors.ReplaceAllString(out, ""), "\n")
	if len(lines) != rows {
		t.Fatalf("%d lines, want %d", len(lines), rows)
	}
	for _, line := range lines {
		cells := []rune(line)
		if len(cells) != cols {
			t.Fatalf("line has %d cells, want %d", len(cells), cols)
		}
		for _, cell := range cells {
			if cell < 0x2800 || cell > 0x28FF {
				t.Fatalf("%q in the frame, want only Braille", cell)
			}
		}
	}
}

// cell is one character of a frame as a terminal shows it.
type cell struct {
	dots   uint8
	fg, bg color.RGBA
}

// palette is the 16 terminal colors used for the pictures: Tokyo Night.
var palette = [16]color.RGBA{
	{0x15, 0x16, 0x1e, 255}, {0xf7, 0x76, 0x8e, 255}, {0x9e, 0xce, 0x6a, 255}, {0xe0, 0xaf, 0x68, 255},
	{0x7a, 0xa2, 0xf7, 255}, {0xbb, 0x9a, 0xf7, 255}, {0x7d, 0xcf, 0xff, 255}, {0xa9, 0xb1, 0xd6, 255},
	{0x41, 0x48, 0x68, 255}, {0xff, 0x89, 0x9d, 255}, {0xb9, 0xf2, 0x7c, 255}, {0xff, 0x9e, 0x64, 255},
	{0x8d, 0xb0, 0xff, 255}, {0xc7, 0xa9, 0xff, 255}, {0xa4, 0xda, 0xff, 255}, {0xc0, 0xca, 0xf5, 255},
}

// black is the terminal background of the default theme.
var black = color.RGBA{0, 0, 0, 255}

// luminance is the brightness of c as the eye sees it (Rec. 709).
func luminance(c color.RGBA) float64 {
	return 0.2126*float64(c.R) + 0.7152*float64(c.G) + 0.0722*float64(c.B)
}

// parse reads a frame the way a terminal would. Faint is drawn halfway to the
// background.
func parse(out string, rows, cols int, ground color.RGBA) [][]cell {
	grid := make([][]cell, rows)
	for i := range grid {
		grid[i] = make([]cell, cols)
	}
	text := color.RGBA{0xc0, 0xca, 0xf5, 255}
	fg, bg, faint := text, ground, false
	x, y := 0, 0
	for len(out) > 0 {
		if strings.HasPrefix(out, "\x1b[") {
			end := strings.IndexByte(out, 'm')
			var args []int
			for _, field := range strings.Split(out[2:end], ";") {
				n, _ := strconv.Atoi(field)
				args = append(args, n)
			}
			out = out[end+1:]
			for i := 0; i < len(args); i++ {
				switch n := args[i]; {
				case n == 0:
					fg, bg, faint = text, ground, false
				case n == 1, n == 22:
					faint = false
				case n == 2:
					faint = true
				case n == 49:
					bg = ground
				case n >= 30 && n <= 37:
					fg = palette[n-30]
				case n >= 90 && n <= 97:
					fg = palette[n-82]
				case (n == 38 || n == 48) && args[i+1] == 2:
					c := color.RGBA{uint8(args[i+2]), uint8(args[i+3]), uint8(args[i+4]), 255}
					if n == 38 {
						fg = c
					} else {
						bg = c
					}
					i += 4
				case n == 38 || n == 48:
					i += 2 // 256-color index: not in the palette, ignored
				}
			}
			continue
		}
		if out[0] == '\n' {
			x, y, out = 0, y+1, out[1:]
			continue
		}
		r := []rune(out[:3])[0]
		out = out[3:]
		ink := fg
		if faint {
			half := func(a, b uint8) uint8 { return uint8((int(a) + int(b)) / 2) }
			ink = color.RGBA{half(fg.R, bg.R), half(fg.G, bg.G), half(fg.B, bg.B), 255}
		}
		if y < rows && x < cols {
			grid[y][x] = cell{uint8(r - 0x2800), ink, bg}
		}
		x++
	}
	return grid
}

// picture renders a frame with 4 pixels per Braille dot.
func picture(out string, rows, cols int, ground color.RGBA) image.Image {
	const px = 4
	img := image.NewRGBA(image.Rect(0, 0, cols*2*px, rows*4*px))
	for y, line := range parse(out, rows, cols, ground) {
		for x, c := range line {
			for i := range 8 * px * px {
				img.Set(x*2*px+i%(2*px), y*4*px+i/(2*px), c.bg)
			}
			// Braille bit of each dot, row by row.
			for k, bit := range []uint8{1, 8, 2, 16, 4, 32, 64, 128} {
				if c.dots&bit != 0 {
					for i := range (px - 1) * (px - 1) {
						img.Set((x*2+k%2)*px+i%(px-1), (y*4+k/2)*px+i/(px-1), c.fg)
					}
				}
			}
		}
	}
	return img
}

func rgb(t testing.TB, hex string) color.RGBA {
	t.Helper()
	n, err := strconv.ParseUint(strings.TrimPrefix(hex, "#"), 16, 32)
	if err != nil {
		t.Fatal(err)
	}
	return color.RGBA{uint8(n >> 16), uint8(n >> 8), uint8(n), 255}
}

func TestRegisters(t *testing.T) {
	t.Parallel()
	h := load(t, nil)
	for key, want := range map[string]string{"name": "Jellyfish", "type": "visualizer"} {
		if got := h.meta.RawGetString(key).String(); got != want {
			t.Errorf("%s = %q, want %q", key, got, want)
		}
	}
	// keymap is for the theme key. Nothing else should be requested.
	var permissions []string
	if list, ok := h.meta.RawGetString("permissions").(*lua.LTable); ok {
		list.ForEach(func(_, v lua.LValue) { permissions = append(permissions, v.String()) })
	}
	if !slices.Equal(permissions, []string{"keymap"}) {
		t.Errorf("permissions = %v, want only keymap", permissions)
	}
	for _, name := range []string{"render", "init", "destroy"} {
		if _, ok := h.plugin.RawGetString(name).(*lua.LFunction); !ok {
			t.Errorf("plugin has no %s function", name)
		}
	}
}

// gopher-lua allows 200 locals per function, and the top level of the file
// counts as one. Keep some headroom so a small edit doesn't stop it loading.
func TestLeavesRoomForLocals(t *testing.T) {
	t.Parallel()
	src, err := os.ReadFile(source)
	if err != nil {
		t.Fatal(err)
	}
	var more strings.Builder
	for i := range 60 {
		fmt.Fprintf(&more, "\nlocal spare%d = %d", i, i)
	}
	L := lua.NewState()
	defer L.Close()
	if _, err := L.LoadString(string(src) + more.String()); err != nil {
		t.Fatalf("no room for 60 more top-level locals: %v", err)
	}
}

func TestFitsPanel(t *testing.T) {
	t.Parallel()
	for _, size := range []struct{ cols, rows int }{{1, 1}, {2, 1}, {3, 2}, {13, 3}, {40, 1}, {76, 7}, {140, 40}, {300, 90}} {
		t.Run(fmt.Sprintf("%dx%d", size.cols, size.rows), func(t *testing.T) {
			t.Parallel()
			h := load(t, nil)
			for i := range 60 {
				checkFrame(t, h.tick(music(128, float64(i)*tick, 1), size.rows, size.cols, tick), size.rows, size.cols)
			}
		})
	}
}
