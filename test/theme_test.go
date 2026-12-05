package test

import (
	"regexp"
	"slices"
	"strings"
	"testing"

	lua "github.com/yuin/gopher-lua"
)

// themeList mirrors THEMES in the plugin, in the order the theme key cycles
// through. terminal is missing because it has no RGB colors.
var themeList = []struct{ name, title, top, rim, core, tentacle, small, hot, drop, back string }{
	{"abyss", "Abyss", "5ad8ff", "9a6bff", "ff5fa8", "c4f4ff", "ff7a6e", "f4fdff", "6dffc8", "000000"},
	{"moon", "Moon", "d4ecff", "8fa8ff", "d39cff", "eef6ff", "8fd8ff", "ffffff", "8affd9", "04060c"},
	{"tokyo-night", "Tokyo Night", "7dcfff", "7aa2f7", "f7768e", "c0caf5", "e0af68", "ffffff", "9ece6a", "1a1b26"},
	{"catppuccin", "Catppuccin", "89dceb", "b4befe", "f5c2e7", "cdd6f4", "fab387", "f9e2af", "a6e3a1", "1e1e2e"},
	{"gruvbox", "Gruvbox", "83a598", "d3869b", "fb4934", "ebdbb2", "fe8019", "fbf1c7", "b8bb26", "282828"},
	{"kode", "Kode", "58c6a2", "9375ee", "ee75d2", "c8f5e6", "deee75", "ffffff", "deee75", "000000"},
}

// glowing finds background colors, the glow behind the bell.
var glowing = regexp.MustCompile(`\x1b\[48;2;[0-9;]+m`)

// warmUp plays three seconds of music.
func warmUp(h *host) {
	h.t.Helper()
	for i := range 60 {
		h.tick(music(128, float64(i)*tick, 1), 12, 60, tick)
	}
}

// nextFrame returns the frame of the tick after warmUp.
func nextFrame(h *host) string {
	h.t.Helper()
	return h.tick(music(128, 3, 1), 12, 60, tick)
}

// frame returns the frame after three seconds of music with a config.
func frame(t *testing.T, config map[string]string) string {
	t.Helper()
	h := load(t, config)
	warmUp(h)
	return nextFrame(h)
}

// A theme looks exactly like its colors set one by one, and is found under
// every spelling of its name.
func TestThemes(t *testing.T) {
	t.Parallel()
	for _, th := range themeList {
		t.Run(th.name, func(t *testing.T) {
			t.Parallel()
			want := frame(t, map[string]string{
				"top": "#" + th.top, "rim": "#" + th.rim, "core": "#" + th.core, "tentacle": "#" + th.tentacle,
				"small": "#" + th.small, "hot": "#" + th.hot, "drop": "#" + th.drop, "back": "#" + th.back,
			})
			if got := frame(t, map[string]string{"theme": th.name}); got != want {
				t.Errorf("theme %q does not match its colors", th.name)
			}
			if !glowing.MatchString(want) {
				t.Error("no glow behind the bell")
			}
			checkFrame(t, want, 12, 60)
		})
	}

	tokyo := frame(t, map[string]string{"theme": "tokyo-night"})
	for _, name := range []string{"Tokyo Night", "tokyonight", "TOKYO_NIGHT", " tokyo night  # the blue one", "tokyo-night-storm"} {
		if frame(t, map[string]string{"theme": name}) != tokyo {
			t.Errorf("theme %q should be tokyo-night", name)
		}
	}
	plain := frame(t, nil)
	if frame(t, map[string]string{"theme": "abyss"}) != plain {
		t.Error("the default theme should be abyss")
	}
	for _, name := range []string{"no such theme", "", "#58c6a2", "tokyo", "7\x1b[2J"} {
		if frame(t, map[string]string{"theme": name}) != plain {
			t.Errorf("theme %q should fall back to the default", name)
		}
	}
	if tokyo == plain {
		t.Error("tokyo-night looks like the default theme")
	}

	// A color in the config overrides the one of the theme.
	if frame(t, map[string]string{"theme": "tokyo-night", "top": "#102030"}) == tokyo {
		t.Error("top in the config does not override the theme")
	}

	// terminal uses palette colors and has no glow.
	term := frame(t, map[string]string{"theme": "terminal"})
	if !strings.Contains(term, "\x1b[22;36m") || glowing.MatchString(term) || strings.Contains(term, "38;2;") {
		t.Error("the terminal theme does not use palette colors only")
	}

	// An unknown name is logged, an empty one is not.
	if h := load(t, map[string]string{"theme": "No Such Theme"}); len(h.warned) != 1 || !strings.Contains(h.warned[0], "nosuchtheme") {
		t.Errorf("warnings for an unknown theme: %q", h.warned)
	}
	if h := load(t, nil); len(h.warned) != 0 {
		t.Errorf("warnings without a config: %q", h.warned)
	}
}

func TestConfig(t *testing.T) {
	t.Parallel()
	for _, tc := range []struct {
		name   string
		config map[string]string
		has    string // in the frame
		glow   bool
	}{
		{"defaults", nil, "\x1b[22;38;2;", true},
		{"no glow", map[string]string{"glow": "off"}, "\x1b[22;38;2;", false},
		{"no glow, spelled Off", map[string]string{"glow": "Off"}, "\x1b[22;38;2;", false},
		{"glow color", map[string]string{"glow": "#ff0000"}, "\x1b[48;2;", true},
		{"palette glow", map[string]string{"glow": "4"}, "\x1b[22;38;2;", false},
		// The glow takes the rim color, and a palette color has no shades.
		{"palette rim", map[string]string{"top": "6", "rim": "6"}, "\x1b[22;36m", false},
		{"palette rim, glow color", map[string]string{"rim": "6", "glow": "#3050ff"}, "\x1b[22;", true},
		{"comment after the value", map[string]string{"top": "244  # gray", "delay_ms": "100 # ms"}, "38;5;244m", true},
		{"junk", map[string]string{"top": "abc", "rim": "#12", "core": "-5", "hot": "", "back": "7", "delay_ms": "x",
			"glow": "on", "tentacles": "many", "company": "-1", "pulse": "loud"}, "\x1b[22;38;2;", true},
		{"too big", map[string]string{"top": "70000", "delay_ms": "99999999999", "tentacles": "1000", "company": "50"},
			"38;5;255m", true},
		{"escape codes", map[string]string{"top": "7\x1b]0;x\x07", "rim": "#ffffff\x1b[2J"}, "\x1b[22;", true},
		{"few tentacles", map[string]string{"tentacles": "6", "company": "0"}, "\x1b[22;38;2;", true},
	} {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			out := frame(t, tc.config)
			if !strings.Contains(out, tc.has) {
				t.Errorf("frame has no %q", tc.has)
			}
			if glowing.MatchString(out) != tc.glow {
				t.Errorf("glow in the frame: %v, want %v", !tc.glow, tc.glow)
			}
			if strings.Contains(out, "\x1b]") || strings.Contains(out, "\x1b[2J") {
				t.Error("an escape code from the config made it into the frame")
			}
			checkFrame(t, out, 12, 60)
		})
	}
	// The counts are honored.
	if frame(t, map[string]string{"tentacles": "6"}) == frame(t, nil) {
		t.Error("tentacles = 6 looks like the default")
	}
	if frame(t, map[string]string{"company": "0"}) == frame(t, nil) {
		t.Error("company = 0 looks like the default")
	}
	// The # of a hex color may be left out.
	if frame(t, map[string]string{"top": "1e1e2e"}) != frame(t, map[string]string{"top": "#1e1e2e"}) {
		t.Error(`top = "1e1e2e" is not the color #1e1e2e`)
	}
	// A color that can't be read gives the one of the theme and a line in
	// the log, once and not again when the theme changes.
	plain := frame(t, nil)
	for _, value := range []string{"#fff", "red", "0x10", "5.5"} {
		h := load(t, map[string]string{"top": value})
		warmUp(h)
		if nextFrame(h) != plain {
			t.Errorf("top = %q changes the picture", value)
		}
		h.press("ctrl+t")
		if len(h.warned) != 1 || !strings.Contains(h.warned[0], "top") {
			t.Errorf("warnings for top = %q: %q", value, h.warned)
		}
	}
	if h := load(t, map[string]string{"top": "244  # gray", "rim": "1e1e2e", "hot": ""}); len(h.warned) != 0 {
		t.Errorf("warnings for colors that are fine: %q", h.warned)
	}
}

// The theme key cycles through the themes, and the pick survives a restart.
// Between the key and the config, whichever changed last wins.
func TestThemeKey(t *testing.T) {
	t.Parallel()
	// after returns the frame after three seconds of music and some presses.
	after := func(h *host, presses int) string {
		t.Helper()
		warmUp(h)
		for range presses {
			h.press("ctrl+t")
		}
		return nextFrame(h)
	}
	names := []string{"abyss", "moon", "tokyo-night", "catppuccin", "gruvbox", "kode", "terminal"}
	titles := []string{"Abyss", "Moon", "Tokyo Night", "Catppuccin", "Gruvbox", "Kode", "Terminal"}
	for presses := range len(names) + 2 {
		want := names[presses%len(names)]
		h := load(t, nil)
		if got := after(h, presses); got != after(load(t, map[string]string{"theme": want}), 0) {
			t.Errorf("%d presses should give the theme %s", presses, want)
		}
		if presses > 0 {
			if said := h.said[len(h.said)-1]; said != "Jellyfish: "+titles[presses%len(names)] {
				t.Errorf("status message after %d presses: %q", presses, said)
			}
		}
	}
	if about := load(t, nil).about["ctrl+t"]; about != "Next theme" {
		t.Errorf("key description: %q", about)
	}

	// The new theme shows right away, also while stopped.
	h := load(t, nil)
	h.status = "stopped"
	before := h.tick([10]float64{}, 12, 60, tick)
	h.press("ctrl+t")
	if h.tick([10]float64{}, 12, 60, tick) == before {
		t.Error("a press does not show while stopped")
	}

	// Other visualizers bind the same key. While the jelly isn't on screen,
	// a press leaves its theme alone.
	h = load(t, nil)
	h.tick(music(128, 0, 1), 12, 60, tick)
	h.clock += 5
	h.press("ctrl+t")
	if len(h.said) > 0 {
		t.Errorf("a press switched the theme while the jelly was not on screen: %q", h.said)
	}
	// Right after switching to another visualizer, too.
	h = load(t, nil)
	h.tick(music(128, 0, 1), 12, 60, tick)
	h.leave()
	h.press("ctrl+t")
	if len(h.said) > 0 {
		t.Errorf("a press right after leaving the jelly switched its theme: %q", h.said)
	}
	// Back on screen, the key works again.
	h.restart(12, 60)
	h.tick(music(128, 0, 1), 12, 60, tick)
	h.press("ctrl+t")
	if len(h.said) != 1 {
		t.Errorf("after coming back, a press gave %q", h.said)
	}

	// The pick survives a restart.
	store := map[string]lua.LValue{}
	h = start(t, nil, store, nil)
	h.tick(music(128, 0, 1), 12, 60, tick)
	h.press("ctrl+t")
	h.press("ctrl+t")
	twoOn := after(load(t, map[string]string{"theme": names[2]}), 0)
	if after(start(t, nil, store, nil), 0) != twoOn {
		t.Error("the picked theme is gone after a restart")
	}
	// A config change after that wins, and a press after that wins again.
	gruvbox := map[string]string{"theme": "gruvbox"}
	if after(start(t, gruvbox, store, nil), 0) != after(load(t, gruvbox), 0) {
		t.Error("the picked theme hides a later config change")
	}
	h = start(t, gruvbox, store, nil)
	h.tick(music(128, 0, 1), 12, 60, tick)
	h.press("ctrl+t")
	kode := after(load(t, map[string]string{"theme": "kode"}), 0) // the one after gruvbox
	if after(start(t, gruvbox, store, nil), 0) != kode {
		t.Error("a pick made after a config change is gone after a restart")
	}
	// A pick that lost against the config stays gone, also when the config
	// goes back to the theme it had when the pick was made.
	store = map[string]lua.LValue{}
	h = start(t, gruvbox, store, nil)
	h.tick(music(128, 0, 1), 12, 60, tick)
	h.press("ctrl+t")
	start(t, map[string]string{"theme": "catppuccin"}, store, nil)
	if after(start(t, gruvbox, store, nil), 0) != after(load(t, gruvbox), 0) {
		t.Error("an old pick came back when the config was set back")
	}
	// Junk in the store gives the default theme.
	for _, junk := range []lua.LValue{lua.LString("no such theme"), lua.LNumber(7), lua.LTrue} {
		odd := map[string]lua.LValue{"theme": junk, "config": lua.LString("")}
		if after(start(t, nil, odd, nil), 0) != after(load(t, nil), 0) {
			t.Errorf("%v in the store should give the default theme", junk)
		}
	}

	// theme_key sets another key, or none. A key reserved by cliamp stays unbound.
	for _, tc := range []struct {
		key, bound string
		taken      []string
	}{
		{"ctrl+n", "ctrl+n", nil},
		{" Ctrl+N  # next", "ctrl+n", nil},
		{"ctrl+]", "ctrl+]", nil},
		{"alt+. # next", "alt+.", nil},
		{"off", "", nil},
		{"", "", nil},
		{"ctrl+t", "", []string{"ctrl+t"}},
	} {
		h := start(t, map[string]string{"theme_key": tc.key}, map[string]lua.LValue{}, tc.taken)
		var bound []string
		for key := range h.keys {
			bound = append(bound, key)
		}
		if tc.bound == "" && len(bound) > 0 || tc.bound != "" && !slices.Equal(bound, []string{tc.bound}) {
			t.Errorf("theme_key %q binds %v, want %q", tc.key, bound, tc.bound)
		}
		checkFrame(t, h.tick(music(128, 0, 1), 12, 60, tick), 12, 60)
	}
}

// `cliamp plugins call Jellyfish theme [name]` sets a theme or lists them.
func TestThemeCommand(t *testing.T) {
	t.Parallel()
	h, want := load(t, nil), load(t, map[string]string{"theme": "tokyo-night"})
	warmUp(h)
	warmUp(want)
	// The shell hands over the words of the name one by one.
	if out := h.call("theme", "Tokyo", "Night"); out != "Tokyo Night" {
		t.Errorf("the command returned %q", out)
	}
	if nextFrame(h) != nextFrame(want) {
		t.Error("the command did not set the theme")
	}
	list := h.call("theme")
	if !strings.Contains(list, "* Tokyo Night") || !strings.Contains(list, "  Abyss") {
		t.Errorf("the command listed\n%s", list)
	}
	// An unknown name says so and lists them too.
	if out := h.call("theme", "No", "Such"); out != "unknown theme: No Such\n"+list {
		t.Errorf("an unknown name returned\n%s", out)
	}
}
