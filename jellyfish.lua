-- Jellyfish: a jellyfish that swims to the music, drawn with Braille dots.
-- It strokes on every beat and swims faster to faster music. Kick, snare and
-- hi-hat each light a different part of it.
--
-- The way through the file: render (at the end) turns the time since the
-- last frame into ticks of 25 ms. play runs a tick of music: it finds the
-- drums, the tempo and the drops in the bands (Music) and moves the jellies
-- (Swimming). rest is a tick of a pause. draw then makes the picture from
-- the state (Drawing), in the colors of the theme (Themes and colors).

local p = plugin.register({
	name = "Jellyfish",
	type = "visualizer",
	version = "0.1.0",
	description = "A jellyfish that swims to the beat",
	permissions = { "keymap" }, -- for the theme key
})

local abs, floor, max, min = math.abs, math.floor, math.max, math.min
local sin, cos, exp, sqrt = math.sin, math.cos, math.exp, math.sqrt
local pi, huge = math.pi, math.huge
local TAU = 2 * pi

local BANDS = 10

-- Simulation step in seconds. Independent of how often cliamp calls render.
local TICK = 0.025

-- Smoothing factor per tick for a rate of r per second.
local function per_tick(r)
	return 1 - exp(-r * TICK)
end

local SILENCE_STOP = 0.5 -- s of silence before the jelly stops swimming
local SURE = 0.5 -- confidence from which the jelly swims by the tempo
local FLUX_LEN = 240 -- ticks of onset history the tempo is read from (6 s)

-- cliamp only strips a trailing "# comment" from quoted values, so config
-- values are parsed by their leading part and the rest is ignored.
local function conf_num(key, default, lo, hi)
	local n = tonumber((p:config(key) or ""):match("^%s*([%d.]+)") or "")
	return max(lo, min(hi, n or default))
end

-- Themes and colors ------------------------------------------------------

local RESET = "\27[0m"

-- A color is a ramp, a step along it and a level of light. The ramps run
-- between two colors of the theme: the bell from its top to its rim, a
-- tentacle from its root to its tip. Levels 1 to 6 go from faint to full,
-- LIT is lightened towards white. A cell keeps the color of the brightest
-- dot drawn into it.
local BELL, BLOOM, CORE, ARM, TENTACLE, SMALL, SNOW, HOT = 1, 2, 3, 4, 5, 6, 7, 8
local STEPS, LIT = 8, 7
local RAMP = STEPS * LIT

local COLOR = {} -- escape sequence per color

-- The glow behind the bell is a background color per cell, mixed from two
-- amounts: the glow of the bell and the pink of its core. GLOW[a * (CORE_LEVELS
-- + 1) + b] has a of GLOW_LEVELS and b of CORE_LEVELS, GLOW_BLOOM the same in
-- the drop color.
local GLOW, GLOW_BLOOM = {}, {}
local GLOW_LEVELS, CORE_LEVELS = 12, 6
local glow_on = false

local THEMES, THEME_ORDER, find_theme, apply_theme

do
	-- Shades from faint to full, as the share of the way from the background
	-- to the color.
	local SHADES = { 0.3, 0.42, 0.56, 0.72, 0.86, 1 }
	local GLOW_MAX, CORE_MAX = 0.4, 0.45
	-- The drop color is far brighter than the rim, so in a bloom the glow
	-- takes only this much of it. More and the bell turns into one patch
	-- of green that hides its lines.
	local BLOOM_SHARE = 0.75

	-- Ends of each ramp, by theme key.
	local ENDS = {
		[BELL] = { "top", "rim" },
		[BLOOM] = { "drop", "core" },
		[CORE] = { "core", "rim" },
		[ARM] = { "core", "rim" },
		[TENTACLE] = { "tentacle", "rim" },
		[SMALL] = { "small", "tentacle" },
		[SNOW] = { "tentacle", "top" },
		[HOT] = { "hot", "hot" },
	}

	-- back is the terminal background the theme is made for. glow defaults
	-- to rim. Colors are hex, or palette indexes for "terminal".
	THEMES = {
		abyss = {
			title = "Abyss",
			top = "5ad8ff",
			rim = "9a6bff",
			core = "ff5fa8",
			tentacle = "c4f4ff",
			small = "ff7a6e",
			hot = "f4fdff",
			drop = "6dffc8",
			back = "000000",
		},
		moon = {
			title = "Moon",
			top = "d4ecff",
			rim = "8fa8ff",
			core = "d39cff",
			tentacle = "eef6ff",
			small = "8fd8ff",
			hot = "ffffff",
			drop = "8affd9",
			back = "04060c",
		},
		tokyonight = {
			title = "Tokyo Night",
			top = "7dcfff",
			rim = "7aa2f7",
			core = "f7768e",
			tentacle = "c0caf5",
			small = "e0af68",
			hot = "ffffff",
			drop = "9ece6a",
			back = "1a1b26",
		},
		catppuccin = {
			title = "Catppuccin",
			top = "89dceb",
			rim = "b4befe",
			core = "f5c2e7",
			tentacle = "cdd6f4",
			small = "fab387",
			hot = "f9e2af",
			drop = "a6e3a1",
			back = "1e1e2e",
		},
		gruvbox = {
			title = "Gruvbox",
			top = "83a598",
			rim = "d3869b",
			core = "fb4934",
			tentacle = "ebdbb2",
			small = "fe8019",
			hot = "fbf1c7",
			drop = "b8bb26",
			back = "282828",
		},
		kode = {
			title = "Kode",
			top = "58c6a2",
			rim = "9375ee",
			core = "ee75d2",
			tentacle = "c8f5e6",
			small = "deee75",
			hot = "ffffff",
			drop = "deee75",
			back = "000000",
		},
		terminal = {
			title = "Terminal",
			top = 6,
			rim = 4,
			core = 5,
			tentacle = 7,
			small = 1,
			hot = 15,
			drop = 2,
			back = "000000",
		},
	}
	-- The order the theme key cycles through.
	THEME_ORDER = { "abyss", "moon", "tokyonight", "catppuccin", "gruvbox", "kode", "terminal" }

	-- "Tokyo Night", "tokyo-night" and "tokyonight" all match, and so does a
	-- name with a suffix like "catppuccin-mocha". Without a match it returns
	-- nil and the normalized name.
	function find_theme(name)
		name = (name or ""):lower():match("^[%w%s_%-]*"):gsub("[^%w]", "")
		if THEMES[name] then
			return name
		end
		for _, known in ipairs(THEME_ORDER) do
			if #known < #name and name:sub(1, #known) == known then
				return known
			end
		end
		return nil, name
	end

	local function hex_rgb(hex)
		return { tonumber(hex:sub(1, 2), 16), tonumber(hex:sub(3, 4), 16), tonumber(hex:sub(5, 6), 16) }
	end

	-- SGR parameter for palette color n.
	local function palette(n)
		if n < 8 then
			return 30 + n
		elseif n < 16 then
			return 82 + n
		end
		return "38;5;" .. n
	end

	local unread = {} -- color keys that were warned about

	function apply_theme(name)
		local def = THEMES[name]

		-- A color key of the config, "#rrggbb" or a palette index, falling
		-- back to the theme. Returns {r, g, b} or {index = n}, or nil for an
		-- optional color that isn't set anywhere.
		local function read_color(key)
			-- Six hex digits are a color, with or without #. A number on its
			-- own is a palette index. The space ends a value that has nothing
			-- after it.
			local value = (p:config(key) or "") .. " "
			local hex = value:match("^%s*#?(%x%x%x%x%x%x)%X")
			local index = not hex and tonumber(value:match("^%s*(%d+)%s") or "")
			if not hex and not index then
				-- "#fff" or "red". Say so once, not on every theme change.
				if value:match("%S") and not unread[key] then
					unread[key] = true
					cliamp.log.warn("can't read the color " .. key .. ", using the one of the theme")
				end
				if type(def[key]) == "number" then
					index = def[key]
				else
					hex = def[key]
				end
			end
			if index then
				return { index = min(index, 255) }
			end
			return hex and hex_rgb(hex)
		end

		-- Shades are mixed from the background so that faint dots fade into
		-- it. That needs RGB, so a palette index for back is ignored.
		local back = read_color("back")
		if back.index then
			back = hex_rgb(def.back)
		end

		local function fg(c, level)
			local n = c.index
			if not n then
				local shade, white = SHADES[min(level, 6)], level == LIT and 0.5 or 0
				local ch = {}
				for i = 1, 3 do
					local v = back[i] + (c[i] - back[i]) * shade
					ch[i] = floor(v + (255 - v) * white + 0.5)
				end
				return string.format("\27[22;38;2;%d;%d;%dm", ch[1], ch[2], ch[3])
			end
			-- A palette color has no shades: faint, normal, bright, bold.
			-- Every sequence starts with 22 because the one before may have
			-- set bold or faint.
			local weight = "22;"
			if level <= 2 then
				weight = "22;2;"
			elseif level == LIT then
				weight = "22;1;"
			end
			if level >= 5 and n < 8 then
				n = n + 8
			end
			return "\27[" .. weight .. palette(n) .. "m"
		end

		local colors = {}
		for _, key in ipairs({ "top", "rim", "core", "tentacle", "small", "hot", "drop" }) do
			colors[key] = read_color(key)
		end
		for ramp, ends in ipairs(ENDS) do
			local a, b = colors[ends[1]], colors[ends[2]]
			for step = 0, STEPS - 1 do
				local c
				if a.index or b.index then
					-- Palette colors can't be mixed, so the ramp switches
					-- halfway.
					c = step < STEPS / 2 and a or b
				else
					local t = step / (STEPS - 1)
					c = { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t }
				end
				for level = 1, LIT do
					COLOR[(ramp - 1) * RAMP + step * LIT + level] = fg(c, level)
				end
			end
		end

		-- glow = "off" or a color; the default is the rim color. It is a
		-- background color in shades, so it needs RGB.
		GLOW, GLOW_BLOOM, glow_on = {}, {}, false
		if (p:config("glow") or ""):lower():match("^%s*off") then
			return
		end
		local glow, core = read_color("glow") or colors.rim, colors.core
		local bloom = colors.drop
		if glow.index or core.index then
			return
		end
		if bloom.index then
			bloom = glow
		end
		glow_on = true
		local function mix(tint, a, b)
			local ch = {}
			for i = 1, 3 do
				local v = back[i] + (tint[i] - back[i]) * a + (core[i] - back[i]) * b
				ch[i] = max(0, min(255, floor(v + 0.5)))
			end
			return string.format("\27[48;2;%d;%d;%dm", ch[1], ch[2], ch[3])
		end
		for a = 0, GLOW_LEVELS do
			for b = 0, CORE_LEVELS do
				local key = a * (CORE_LEVELS + 1) + b
				local share_a, share_b = GLOW_MAX * a / GLOW_LEVELS, CORE_MAX * b / CORE_LEVELS
				GLOW[key] = key == 0 and "\27[49m" or mix(glow, share_a, share_b)
				GLOW_BLOOM[key] = key == 0 and "\27[49m" or mix(bloom, BLOOM_SHARE * share_a, share_b)
			end
		end
	end
end

-- The theme key saves its pick in the store, together with the theme the
-- config named at that time. On the next start the pick wins as long as the
-- config still names the same theme, so whichever changed last counts.
local theme, theme_changed = "abyss", false

-- Time of the last render. Other visualizers bind the same key, so it only
-- counts while the jelly is on screen. destroy runs when cliamp switches
-- to another visualizer and clears it.
local shown_at = -huge

do
	local cfg_theme = p:config("theme") or ""
	local saved = cliamp.store.get("theme")
	if type(saved) == "string" and THEMES[saved] and cliamp.store.get("config") == cfg_theme then
		theme = saved
	else
		if saved ~= nil then
			-- The config changed since. Drop the pick, or it comes back when
			-- the config is set back to the old theme.
			cliamp.store.clear()
		end
		local found, unknown = find_theme(cfg_theme)
		if found then
			theme = found
		elseif unknown ~= "" then
			cliamp.log.warn("unknown theme " .. unknown .. ", using " .. theme)
		end
	end
	apply_theme(theme)

	local function set_theme(name)
		theme, theme_changed = name, true
		apply_theme(name)
		cliamp.store.set("theme", name)
		cliamp.store.set("config", cfg_theme)
		cliamp.message("Jellyfish: " .. THEMES[name].title)
	end

	-- theme_key = "off" leaves the key unbound. The key is the first word,
	-- so a comment after it is dropped and "ctrl+]" stays whole.
	local key = (p:config("theme_key") or "ctrl+t"):lower():match("^%s*(%S*)")
	if key ~= "" and key ~= "off" then
		local ok, err = p:bind(key, "Next theme", function()
			-- A paused or stopped player renders every 1.5 s, so one
			-- missing frame doesn't mean the jelly is gone.
			if os.clock() - shown_at > 3 then
				return
			end
			for i, name in ipairs(THEME_ORDER) do
				if name == theme then
					return set_theme(THEME_ORDER[i % #THEME_ORDER + 1])
				end
			end
		end)
		if not ok then
			cliamp.log.warn("can't bind " .. key .. ": " .. tostring(err))
		end
	end

	-- cliamp plugins call "Jellyfish" theme [name]. The shell splits
	-- "Tokyo Night" into two arguments.
	p:command("theme", function(args)
		local asked = table.concat(args, " ")
		local name = find_theme(asked)
		if name then
			set_theme(name)
			return THEMES[name].title
		end
		local lines = {}
		if asked:match("%S") then
			lines[1] = "unknown theme: " .. asked
		end
		for _, known in ipairs(THEME_ORDER) do
			lines[#lines + 1] = (known == theme and "* " or "  ") .. THEMES[known].title
		end
		return table.concat(lines, "\n")
	end)
end

-- pulse scales how much of the beat shows: 0 is off, 2 is double.
local PULSE = conf_num("pulse", 1, 0, 2)

local TENTACLES = floor(conf_num("tentacles", 16, 6, 24))
local COMPANY = floor(conf_num("company", 2, 0, 3))

-- State -----------------------------------------------------------------

local s

local function filled(n, v)
	local t = {}
	for i = 1, n do
		t[i] = v
	end
	return t
end

-- Stable pseudo-random number in [0, 1) for item i. slot selects the stream.
local function hash(i, slot)
	local x = sin(i * 12.9898 + slot * 78.233) * 43758.5453
	return x - floor(x)
end

-- The body of a jelly, in units of its bell radius. The bell is a dome
-- around the y axis (y points down), from its apex at latitude 0 to its rim
-- at 1. A stroke squeezes it narrow and tall and curls the rim in.
local ARC = 1.72 -- angle from the apex to the rim, a bit past the equator
local HEIGHT = 0.8
local SQUEEZE, STRETCH, CURL = 0.3, 0.22, 0.4
local LAPPETS, LAPPET = 16, 0.035 -- scallops along the rim
local WOBBLE = 0.03
local RIM_Y = -HEIGHT * cos(ARC) -- how far the rim hangs below the middle

local FOCAL = 8 -- distance of the camera from the big jelly, in bell radii

-- Tentacles hang from the rim, four oral arms from under the middle. Both are
-- chains of nodes in the world, so they trail behind the bell.
local TENTACLE_LEN, TENTACLE_NODES = 2.7, 16
local ARM_LEN, ARM_NODES, ARM_FROM = 1.5, 10, 0.16

-- Makes a chain of n nodes, length long in all. It is put in place at the
-- first move.
local function new_rope(n, length, angle, band)
	local r = {
		n = n,
		seg = length / (n - 1),
		angle = angle, -- around the axis of the bell
		band = band,
		phase = hash(angle * 17 + band, 3) * TAU,
		fresh = true,
		x = filled(n, 0),
		y = filled(n, 0),
		z = filled(n, 0),
		ox = filled(n, 0),
		oy = filled(n, 0),
		oz = filled(n, 0),
	}
	return r
end

-- A jelly lives in a layer at depth d: 1 for the big one, less for those
-- further back. x, y and z are in that layer, in bell radii of the big one.
local function new_jelly(seed, size, depth, tentacles, nodes, ramp)
	local j = {
		seed = seed,
		size = size,
		depth = depth,
		ramp = ramp,
		x = 0,
		y = 0,
		z = 0, -- towards the camera
		vx = 0,
		vy = 0,
		vz = 0,
		-- Its axis leans sideways by heading and tips towards the camera by
		-- tip. Each stroke sets a new aim for both, and the jelly turns to
		-- it while it glides, so it swims in curves.
		heading = 0,
		tip = 0,
		aim_heading = 0,
		aim_tip = 0,
		strokes = 0,
		turn_at = 0, -- time from which a stroke picks the next aim
		ch = 1, -- cos and sin of heading and tip
		sh = 0,
		ct = 1,
		st = 0,
		spin = hash(seed, 1) * TAU,
		twirl_at = -huge, -- time of the last drop it spun on
		twirl = 0, -- how far the bell has turned in that spin, and how far
		swirl = 0, -- the roots of the tentacles go along
		stroke_at = -huge,
		contract = 0.3, -- s the last stroke took to contract, and to relax
		relax = 0.8,
		peak = 0, -- squeeze at the end of the contraction
		push = 0, -- and how hard that stroke pushes
		from = 0, -- and at its start
		c = 0, -- squeeze now, about 0..1
		due = huge, -- time of its next stroke, for the small ones
		tentacles = {},
		arms = {},
	}
	for i = 1, tentacles do
		local angle = (i - 0.5) / tentacles * TAU
		local length = TENTACLE_LEN * (0.8 + 0.4 * hash(seed + i, 2))
		j.tentacles[i] = new_rope(nodes, length, angle, (i - 1) % BANDS + 1)
	end
	for i = 1, 4 do
		local angle = (i - 0.5) / 4 * TAU
		j.arms[i] = new_rope(floor(nodes * ARM_NODES / TENTACLE_NODES + 0.5), ARM_LEN * (0.9 + 0.2 * hash(seed + i, 4)),
			angle, i)
	end
	return j
end

local function reset()
	s = {
		played = 0, -- s of playback; stands still while paused
		time = 0, -- s of everything, also pauses
		loud = 0, -- overall level, smoothed, 0..1
		playing = false,
		-- In a pause the water holds its breath. hush is how fast time
		-- still runs, from 1 down to 0; slow is the time it has to run.
		hush = 1,
		slow = 0,
		mute = 0, -- s left in which hits are ignored
		has_prev = false,

		-- Tempo. flux is a ring of the onset strength per tick, the newest
		-- at flux_head. beat is the period in s (0 = none yet), beat_at the
		-- time of a beat. rival is a period that may take over, rival_count
		-- how many checks in a row it has won.
		flux = filled(FLUX_LEN, 0),
		flux_head = FLUX_LEN,
		since_tempo = 0, -- ticks
		beat = 0,
		beat_at = 0,
		confidence = 0, -- 0..1
		rival = 0,
		rival_count = 0,
		beats = 0, -- beats so far, for the weak strokes

		-- Slow averages of the top three bands and of all of them. Music
		-- with hardly any highs, like lo-fi, counts as calm.
		avg_top = 0,
		avg_all = 0,
		calm = false,

		-- Drops: a short energy average against a long one.
		energy_fast = 0,
		energy_slow = 0,
		drop_at = -huge,
		drop = 0, -- envelope, 0..1
		-- A mid average against a very long one: how loud this part of the
		-- track is, -1 to 1. low is how long it has been clearly quieter.
		energy_mid = 0,
		energy_long = 0,
		swell = 0,
		low = 0,
		loud_part = false, -- the mid average is up, until it falls back
		burst = 0, -- strokes left of the drop
		heard = 0, -- s of sound since the last silence
		quiet = SILENCE_STOP, -- s of silence

		-- thump is the pulse of the beat and snap that of the snare: both
		-- jump on a hit and decay right away. predicted_at is the last beat
		-- that came from the tempo instead of a kick.
		thump = 0,
		snap = 0,
		predicted_at = -huge,
		beat_phase = 0,

		kick_at = -huge,
		snare_at = -huge,
		snare_side = 0,
		hat_count = 0,
		hat_at = -huge,
		hat_strength = 0,

		-- Range of each band. Starts inverted, so the first frame sets it.
		band_min = filled(BANDS, 1),
		band_max = filled(BANDS, 0),
		level = filled(BANDS, 0), -- each band within its range, smoothed
		prev = filled(BANDS, 0),
		typical = { 0, 0, 0 }, -- usual hit strength per drum
		last_bands = filled(BANDS, 0), -- the bands of the previous frame
		clean = filled(BANDS, 0),
		mid_bands = filled(BANDS, 0),

		-- Kick, snare, hi-hat. A hit is a rise over bands from..to that
		-- tops mean + k * deviation of the recent rises, and floor. gap is
		-- the least distance between two hits in ticks: 240 kicks a minute.
		onsets = {
			{ from = 1, to = 3, k = 2.0, floor = 0.05, gap = 10 },
			{ from = 4, to = 6, k = 2.0, floor = 0.04, gap = 8 },
			{ from = 7, to = 10, k = 1.8, floor = 0.025, gap = 6 },
		},

		-- The camera follows the big jelly. Its speed smears the snow.
		cam_x = 0,
		cam_y = 0,
		cam_vx = 0,
		cam_vy = 0,
		pace = 0, -- how fast the big jelly rises, averaged over a few strokes
		-- How lively the water is: 1 up to TEMPO_FROM BPM, more above.
		-- flow is the time of the water, which runs faster with it.
		tempo = 1,
		flow = 0,

		-- What the panel shows, in bell radii: half its width, and how far
		-- it reaches above and below the middle of the bell.
		view_half = 2,
		view_up = 1,
		view_down = 3,

		rings = {}, -- the vortex rings the strokes leave behind
		ring_count = 0,
	}
	for _, o in ipairs(s.onsets) do
		o.mean, o.dev, o.since, o.over = 0.03, 0.02, o.gap, 0
	end
	for i = 1, 6 do
		s.rings[i] = { at = -huge }
	end

	s.hero = new_jelly(1, 1, 1, TENTACLES, TENTACLE_NODES, BELL)
	s.company = {}
	for i = 1, COMPANY do
		local j = new_jelly(i * 7 + 3, 0.32 + 0.12 * hash(i, 5), 0.55 + 0.2 * hash(i, 6), 8, 9, SMALL)
		j.x, j.y = (hash(i, 7) - 0.5) * 6, (hash(i, 8) - 0.6) * 4
		s.company[i] = j
	end
end

reset()

-- Swimming -------------------------------------------------------------

-- stroke makes a jelly push off, swim moves all of them by a tick.
local stroke, swim, bell_point, orient, ring_state

do
	local CONTRACT, RELAX = 0.3, 0.8 -- s of a stroke, at most
	local OVERSHOOT = 0.12 -- how far the bell flares out while it relaxes
	local THRUST = 6 -- bell radii/s² while it contracts
	local DRAG = 2.2 -- per second
	local SINK = 0.18 -- bell radii/s² down when it doesn't swim
	local SPIN = 0.1 -- rad/s around its axis
	local TWIRL_TIME = 1.4 -- s a whole turn takes on a drop
	local SWIRL = 0.6 -- rad the roots of the tentacles turn along, at most
	-- Most it leans sideways and tips towards or away from the camera, and
	-- most it aims for with a stroke.
	local LEAN, TIP = 0.8, 0.7
	local AIM_LEAN, AIM_TIP = 0.7, 0.6
	local K_TURN = per_tick(0.9)
	local CAM_X = 0.35 -- per second, at tempo 1
	local K_CAM_Y = per_tick(2.4)
	local K_PACE = per_tick(0.6)
	-- Faster music makes it swim harder and the water flow faster. Up to
	-- TEMPO_FROM BPM, like lo-fi, it swims as it likes to.
	local TEMPO_FROM, TEMPO_MAX = 70, 2.5
	local K_TEMPO = per_tick(0.5)
	local NEAR, FAR = 2, -3 -- how close it comes and how far it goes

	-- The water: drag per tick, a slow sinking and a current that sways
	-- the chains, more with the band of each tentacle.
	local DAMP = 0.92
	-- Share of the pull of the chain that doesn't turn into speed. Without
	-- it a lunge flings the tentacles up over the bell.
	local CALM = 0.8
	local FALL = 1.6 -- bell radii/s²
	local SWAY, SWAY_LOUD = 0.45, 0.9

	local RING_LIFE = 1.8

	-- Squeeze of the bell at age s into a stroke.
	local function squeeze(j, age)
		if age < j.contract then
			local u = age / j.contract
			return j.from + (j.peak - j.from) * u * u * (3 - 2 * u)
		end
		local u = (age - j.contract) / j.relax
		if u >= 1 then
			return 0
		end
		return j.peak * (1 - u) * (1 - u) * (1 + 2 * u) - OVERSHOOT * j.peak * sin(pi * u)
	end

	-- A point on the surface of the bell at latitude f and angle a, in the
	-- body of j: before it leans and tips, in its own bell radii.
	function bell_point(j, f, a)
		local c = j.c
		local t = f * (ARC + CURL * c)
		local r = (1 - SQUEEZE * c) * sin(t)
		a = a + j.spin + j.twirl
		r = r * (1 + WOBBLE * f * sin(3 * a + 1.3 * s.time + j.seed) + LAPPET * f ^ 8 * cos(LAPPETS * a))
		return r * cos(a), -HEIGHT * (1 + STRETCH * c) * cos(t), r * sin(a)
	end

	-- Turns a point of the body of j into an offset from its middle in the
	-- world: tipped, leaned and scaled to its size.
	function orient(j, x, y, z)
		local y1, z1 = y * j.ct - z * j.st, y * j.st + z * j.ct
		return (x * j.ch - y1 * j.sh) * j.size, (x * j.sh + y1 * j.ch) * j.size, z1 * j.size
	end

	-- push is how hard it pushes, if not as hard as it squeezes.
	function stroke(j, strength, push)
		j.from = j.c
		j.peak = max(j.c, strength)
		j.push = max(j.c, push or strength)
		j.stroke_at = s.time
		-- On a fast beat it squeezes quicker and glides less, so the next
		-- stroke doesn't catch it half open. Without a beat it can trust,
		-- it takes its time.
		local beat = s.beat > 0 and s.confidence >= SURE and s.beat or 1.2
		j.contract, j.relax = min(CONTRACT, 0.38 * beat), min(RELAX, 0.9 * beat)
		-- A real jelly steers by squeezing one side harder. Here a stroke
		-- picks the next direction every two to four seconds, and the jelly
		-- swims a curve towards it. By time, not by strokes, so it doesn't
		-- wag to fast music.
		j.strokes = j.strokes + 1
		if s.time >= j.turn_at then
			local n = j.strokes + j.seed * 7
			j.turn_at = s.time + 2.2 + 2 * hash(n, 50)
			j.aim_heading = (2 * hash(n, 51) - 1) * AIM_LEAN
			j.aim_tip = (2 * hash(n, 52) - 1) * AIM_TIP
		end
		-- The water the bell pushes out rolls up into a ring.
		s.ring_count = s.ring_count + 1
		local ring = s.rings[s.ring_count % #s.rings + 1]
		local rx, ry, rz = orient(j, 0, RIM_Y, 0)
		local ax, ay, az = orient(j, 0, 1, 0)
		ring.x, ring.y, ring.z = j.x + rx, j.y + ry, j.z + rz
		ring.dx, ring.dy, ring.dz = ax / j.size, ay / j.size, az / j.size
		ring.ch, ring.sh, ring.ct, ring.st = j.ch, j.sh, j.ct, j.st
		ring.size, ring.depth, ring.at, ring.strength = j.size, j.depth, s.time, strength
	end

	-- Moves rope r of j by a tick. ax, ay, az is where it hangs, in the
	-- world.
	local function move_rope(j, r, ax, ay, az, push)
		local x, y, z, ox, oy, oz = r.x, r.y, r.z, r.ox, r.oy, r.oz
		local n, seg = r.n, r.seg * j.size
		if r.fresh then
			r.fresh = false
			for i = 1, n do
				x[i], y[i], z[i] = ax, ay + (i - 1) * seg, az
				ox[i], oy[i], oz[i] = x[i], y[i], z[i]
			end
		end
		x[1], y[1], z[1] = ax, ay, az
		local tt = TICK * TICK * j.size
		local wave = s.flow * 0.9 + r.phase
		for i = 2, n do
			local px, py, pz = x[i], y[i], z[i]
			local bend = wave + i * 0.35
			x[i] = px + (px - ox[i]) * DAMP + push * sin(bend) * tt
			y[i] = py + (py - oy[i]) * DAMP + FALL * tt
			z[i] = pz + (pz - oz[i]) * DAMP + push * cos(bend * 0.8) * tt
			ox[i], oy[i], oz[i] = px, py, pz
		end
		-- Each node keeps its distance to the one before. Pulling them in
		-- order from the root is stable, and it is all a chain in water
		-- needs.
		for i = 2, n do
			local dx, dy, dz = x[i] - x[i - 1], y[i] - y[i - 1], z[i] - z[i - 1]
			local d = sqrt(dx * dx + dy * dy + dz * dz)
			local nx, ny, nz = x[i - 1], y[i - 1] + seg, z[i - 1]
			if d > 1e-9 then
				local k = seg / d
				nx, ny, nz = nx + dx * k, ny - seg + dy * k, nz + dz * k
			end
			ox[i], oy[i], oz[i] = ox[i] + (nx - x[i]) * CALM, oy[i] + (ny - y[i]) * CALM, oz[i] + (nz - z[i]) * CALM
			x[i], y[i], z[i] = nx, ny, nz
		end
	end

	-- lean is added to the aim of the heading, to keep j in view.
	local function move_jelly(j, lean, active)
		local age = s.time - j.stroke_at
		j.c = squeeze(j, age)
		local thrust = active and age < j.contract and THRUST * j.push * s.tempo or 0

		-- Turning back is part of the aim: away from the camera when it came
		-- close, and the other way round.
		local heading = max(-LEAN, min(LEAN, j.aim_heading + lean))
		local tip = max(-TIP, min(TIP, j.aim_tip + 0.3 * j.z))
		j.heading = j.heading + (heading - j.heading) * K_TURN
		j.tip = j.tip + (tip - j.tip) * K_TURN
		j.ch, j.sh, j.ct, j.st = cos(j.heading), sin(j.heading), cos(j.tip), sin(j.tip)

		-- It pushes along its axis, which points up out of the apex.
		local push = thrust * TICK
		local slow = 1 - DRAG * TICK
		j.vx = (j.vx + j.sh * j.ct * push) * slow
		j.vy = (j.vy - j.ch * j.ct * push + SINK * TICK) * slow
		j.vz = (j.vz - j.st * push) * slow
		local move = j.size * TICK
		j.x, j.y = j.x + j.vx * move, j.y + j.vy * move
		j.z = max(FAR, min(NEAR, j.z + j.vz * move))
		j.spin = j.spin + SPIN * TICK
		-- On a drop the bell spins once around its axis, easing in and out.
		-- The tentacles only twist a little and then hang as before, or
		-- they would fly out like a skirt.
		local u = (s.time - j.twirl_at) / TWIRL_TIME
		if u >= 0 and u <= 1 then
			j.twirl, j.swirl = TAU * u * u * (3 - 2 * u), SWIRL * sin(pi * u)
		else
			j.twirl, j.swirl = 0, 0
		end

		for _, r in ipairs(j.tentacles) do
			local bx, by, bz = orient(j, bell_point(j, 1, r.angle - j.twirl + j.swirl))
			move_rope(j, r, j.x + bx, j.y + by, j.z + bz, SWAY + SWAY_LOUD * s.level[r.band])
		end
		local under = RIM_Y * 0.5
		for _, r in ipairs(j.arms) do
			local a = r.angle + j.spin
			local reach = ARM_FROM * (1 - SQUEEZE * j.c)
			local bx, by, bz = orient(j, reach * cos(a), under, reach * sin(a))
			move_rope(j, r, j.x + bx, j.y + by, j.z + bz, SWAY)
		end
	end

	-- Puts a small jelly that left the view back in on the other side.
	local function shift(j, dx, dy)
		j.x, j.y = j.x + dx, j.y + dy
		for _, list in ipairs({ j.tentacles, j.arms }) do
			for _, r in ipairs(list) do
				for i = 1, r.n do
					r.x[i], r.ox[i] = r.x[i] + dx, r.ox[i] + dx
					r.y[i], r.oy[i] = r.y[i] + dy, r.oy[i] + dy
				end
			end
		end
	end

	local function wrap(j, index)
		-- Further away it covers less of the panel, so the view reaches
		-- further at its depth.
		local d = j.depth * FOCAL / (FOCAL - j.z)
		-- Where it comes in: above the panel with all of its tentacles, or
		-- just below it. It leaves a bit further out, so it doesn't bounce.
		local top = s.cam_y - s.view_up / d - j.size * (TENTACLE_LEN * 1.2 + 1)
		local bottom = s.cam_y + s.view_down / d + j.size
		local wide = s.view_half / d + 2 * j.size
		local x = (j.x - s.cam_x) / wide
		if j.y > bottom + j.size then
			-- The camera rose past it: in again from above, somewhere else.
			local side = (hash(index + s.time, 9) - 0.5) * 1.6 * wide
			shift(j, s.cam_x + side - j.x, top - j.y)
		elseif j.y < top - j.size then
			shift(j, 0, bottom - j.y)
		elseif abs(x) > 1 then
			shift(j, -2 * wide * (x > 0 and 1 or -1), 0)
		end
	end

	-- active is false during a pause: nobody strokes, everybody drifts.
	function swim(active)
		local hero = s.hero
		local tempo = 1
		if s.beat > 0 and s.confidence >= SURE then
			tempo = max(1, min(TEMPO_MAX, 60 / s.beat / TEMPO_FROM))
		end
		s.tempo = s.tempo + (tempo - s.tempo) * K_TEMPO
		s.flow = s.flow + s.tempo * TICK
		-- The camera follows it sideways only loosely, so its curves show.
		-- When it gets too far off the middle it turns back.
		move_jelly(hero, -0.2 * (hero.x - s.cam_x), active)
		for i, j in ipairs(s.company) do
			-- An answer that was due in a pause is dropped.
			if s.time >= j.due or not active then
				if active then
					stroke(j, 0.8)
				end
				j.due = huge
			end
			move_jelly(j, 0, active)
			wrap(j, i)
		end
		-- The camera rises at the pace of the jelly and closes in on it, so
		-- a stroke shows as a lunge but the jelly stays in its place.
		local x, y = s.cam_x, s.cam_y
		s.pace = s.pace + (hero.vy * hero.size - s.pace) * K_PACE
		-- Faster music, faster swimming: the camera keeps up sideways.
		s.cam_x = x + (hero.x - x) * per_tick(CAM_X * s.tempo)
		s.cam_y = y + (hero.y - y) * K_CAM_Y + s.pace * TICK
		s.cam_vx, s.cam_vy = (s.cam_x - x) / TICK, (s.cam_y - y) / TICK
	end

	-- How far a vortex ring has come at age s: it slows down and widens.
	function ring_state(age)
		local u = age / RING_LIFE
		if u < 0 or u > 1 then
			return nil
		end
		return 0.9 * (1 - exp(-age * 1.8)), 0.75 + 0.7 * u, 1 - u
	end
end

-- Music ------------------------------------------------------------------

-- play runs the ticks of one frame of playback, rest one tick of a pause.
local play, rest

do
	-- The tempo is read every TEMPO_EVERY ticks, as a beat of LAG_MIN to
	-- LAG_MAX ticks (60 to 185 BPM). Hi-hats count half in the flux, or the
	-- eighths pass for the beat.
	local TEMPO_EVERY = 20
	local LAG_MIN, LAG_MAX = 13, 40
	local FLUX_WEIGHT = { 1, 1, 0.5 }
	local PRIOR_WIDTH = 1.0 -- octaves
	-- The bands can't tell a beat from half or double of it, so the period
	-- is folded into one octave: FOLD to 2 * FOLD seconds (85 to 170 BPM),
	-- or 55 to 110 BPM for calm music. Music turns calm when the top bands
	-- hold less than MUFFLED of the level, and lively again above BRIGHT.
	local FOLD, FOLD_CALM = 0.5 / 2 ^ 0.5, 0.55
	local MUFFLED, BRIGHT = 0.045, 0.06
	local FOLD_SLACK = 1.08 -- the beat may be this far outside the octave before it's refolded
	local SALIENT = 1.5 -- best score against the mean score, to count as a beat
	local SAME = 0.06 -- periods this close are the same tempo
	local MARGIN = 1.3 -- another tempo has to score this much better
	local RIVAL_WINS = 3 -- this many checks in a row to take over
	local CONF_STEP = 0.25
	local PHASES = 16

	-- It strokes on every beat, so it swims faster to faster music. Above
	-- ACCENT BPM every other stroke squeezes less, or it would look like it
	-- flails. It still pushes as hard, so faster is always faster.
	local ACCENT, WEAK = 120, 0.55
	local KICK_GAP = 0.9 -- s between strokes on kicks, while there is no tempo
	local LEAST_GAP = 0.3 -- s between strokes on the beat, when the beat was just re-read
	local IDLE_GAP = 1.7 -- s between strokes when there is music but no beat
	local IDLE_STRENGTH = 0.55
	local BURST, BURST_GAP = 2, 0.42 -- extra strokes of a drop

	-- A drop: the short energy average jumps above the long one.
	local DROP_RATIO = 1.5
	local DROP_FLOOR = 0.12
	local DROP_GAP = 8.0 -- s between drops
	local DROP_WARMUP = 4.0 -- s of music before a drop counts
	local SILENCE = 0.02
	local NEW_TRACK = 3.0 -- s of silence after which the music counts as another track
	local MUTE = 0.3 -- s without hits after a break, while the bands rise again
	local DROP_RISE = 0.15
	local DROP_FADE = 2.0
	local DROP_LIFE = 5
	-- A lift: the music comes back to LIFT_BACK of its long average after
	-- LIFT_BREAK s below LIFT_LOW of it, or a part of it is LIFT_LOUD times
	-- as loud. A chorus after a verse, a drop after a break.
	local LIFT_BREAK, LIFT_LOW, LIFT_BACK, LIFT_LOUD = 1.5, 0.6, 0.8, 1.25
	local K_MID, K_LONG = per_tick(0.5), per_tick(0.05)

	-- A predicted beat fires LEAD seconds early, because the bands lag the
	-- sound.
	local LEAD = 0.05
	local BEAT_THUMP = 0.7 -- its thump at full confidence

	local HIT_TYPICAL = 0.6 -- strength of a hit as strong as the recent ones
	local HAT_WAIT = 2 -- no hi-hat within this many ticks of a snare

	local BAND_RELAX = 0.08 -- how fast the range of a band closes in, per second
	local BAND_SPAN = 0.12 -- its least width

	local K_LOUD = per_tick(1.5)
	local K_LEVEL_UP, K_LEVEL_DOWN = per_tick(12), per_tick(6)
	local K_FAST, K_SLOW = per_tick(4.0), per_tick(0.15)
	local K_THUMP, K_SNAP = per_tick(8), per_tick(11)

	-- Tracks each band against its own recent range. Returns the overall
	-- loudness, 0..1.
	local function track_levels(bands)
		local lo, hi, level = s.band_min, s.band_max, s.level
		local loud = 0
		for i = 1, BANDS do
			local b = bands[i]
			hi[i] = max(b, hi[i] - BAND_RELAX * TICK)
			lo[i] = min(b, lo[i] + BAND_RELAX * TICK)
			local v = (b - lo[i]) / max(hi[i] - lo[i], BAND_SPAN)
			local old = level[i]
			level[i] = old + (v - old) * (v > old and K_LEVEL_UP or K_LEVEL_DOWN)
			loud = loud + v / BANDS
		end
		return loud
	end

	-- A beat also repeats at its multiples, so half and double tempo fit
	-- the music just as well. PRIOR prefers the period closest to 0.5 s.
	-- It is indexed in quarter ticks from LAG_MIN, like scores below.
	local PRIOR = {}
	for i = 0, (LAG_MAX - LAG_MIN) * 4 do
		local octaves = math.log((LAG_MIN + i / 4) * TICK / 0.5) / math.log(2)
		PRIOR[i] = exp(-0.5 * (octaves / PRIOR_WIDTH) ^ 2)
	end

	-- Scratch tables of estimate_tempo: the flux oldest first, the same
	-- smoothed and less its mean, its autocorrelation by lag in ticks, the
	-- score per period, and the flux summed per part of a beat.
	local raw, wave, acf, scores, phases = {}, {}, {}, {}, {}
	local ACF_MAX = 4 * LAG_MAX + 3 -- refining the period looks 3 ticks past 4 beats

	-- Autocorrelation at a fractional lag.
	local function acf_at(lag)
		local whole = floor(lag)
		return acf[whole] + (acf[whole + 1] - acf[whole]) * (lag - whole)
	end

	-- Where the top of a peak lies between its three samples, as an offset
	-- of -0.5..0.5 from the middle one.
	local function peak_offset(before, top, after)
		local bend = before - 2 * top + after
		if not (bend < 0) then
			return 0
		end
		return max(-0.5, min(0.5, 0.5 * (before - after) / bend))
	end

	-- Music repeats every two beats more than every single one, and its
	-- eighths repeat too, so a period may be double the beat or half of it.
	-- fold_period moves it into the octave for the current mood.
	local function fold_period(period)
		local least = s.calm and FOLD_CALM or FOLD
		while period >= 2 * least do
			period = period / 2
		end
		while period < least do
			period = period * 2
		end
		return period
	end

	-- Decides between calm and lively from the share of the top bands, and
	-- refolds the beat when that changes.
	local function update_calm(top, all)
		if all < SILENCE then
			return
		end
		if s.avg_all == 0 then
			s.avg_top, s.avg_all = top, all
		end
		s.avg_top = s.avg_top + (top - s.avg_top) * K_SLOW
		s.avg_all = s.avg_all + (all - s.avg_all) * K_SLOW
		local share = s.avg_top / s.avg_all
		local calm = s.calm
		if share < MUFFLED then
			calm = true
		elseif share > BRIGHT then
			calm = false
		end
		if calm ~= s.calm then
			s.calm = calm
			if s.beat > 0 then
				s.beat = fold_period(s.beat)
			end
		end
	end

	-- Forgets the tempo and the mood, so the next track is read like the
	-- first one. Otherwise lo-fi after techno swims at double tempo until the
	-- slow averages have come down, which takes twenty seconds.
	local function forget_tempo()
		for i = 1, FLUX_LEN do
			s.flux[i] = 0
		end
		s.beat, s.confidence, s.rival, s.rival_count = 0, 0, 0, 0
		s.avg_all = 0 -- update_calm starts over
	end

	-- How well the current beat still fits: the best score near its period,
	-- near half of it and near double.
	local function current_score()
		local best = 0
		for octave = -1, 1 do
			local ticks = s.beat * 2 ^ octave / TICK
			local from = math.ceil((ticks * (1 - SAME) - LAG_MIN) * 4)
			local to = floor((ticks * (1 + SAME) - LAG_MIN) * 4)
			for i = max(0, from), min((LAG_MAX - LAG_MIN) * 4, to) do
				best = max(best, scores[i])
			end
		end
		return best
	end

	-- Reads the beat from the rises of all bands instead of the kicks alone:
	-- a breakbeat has its kicks off the beat and the snare on it. The beat is
	-- the lag at which the flux repeats, at its multiples too.
	local function estimate_tempo()
		-- A beat rarely falls on a tick, so its rise shows up a tick early
		-- or late. Without smoothing, those beats don't correlate.
		local flux, head = s.flux, s.flux_head
		local mean = 0
		for i = 1, FLUX_LEN do
			raw[i] = flux[(head + i - 1) % FLUX_LEN + 1]
			mean = mean + raw[i] / FLUX_LEN
		end
		raw[-1], raw[0], raw[FLUX_LEN + 1], raw[FLUX_LEN + 2] = 0, 0, 0, 0
		local power = 0
		for i = 1, FLUX_LEN do
			local v = (raw[i - 2] + 2 * raw[i - 1] + 3 * raw[i] + 2 * raw[i + 1] + raw[i + 2]) / 9
			v = max(0, v - mean)
			wave[i] = v
			power = power + v * v
		end
		local best, lag, total = 0, 0, 0
		if power > 1e-6 then
			for l = LAG_MIN, ACF_MAX do
				local sum = 0
				for t = l + 1, FLUX_LEN do
					sum = sum + wave[t] * wave[t - l]
				end
				acf[l] = sum / (FLUX_LEN - l)
			end
			for i = 0, (LAG_MAX - LAG_MIN) * 4 do
				local l = LAG_MIN + i / 4
				local score = (acf_at(l) + acf_at(2 * l) + acf_at(3 * l) + acf_at(4 * l)) * PRIOR[i]
				scores[i] = score
				total = total + score
				if score > best then
					best, lag = score, l
				end
			end
		end
		if best <= 0 or best * ((LAG_MAX - LAG_MIN) * 4 + 1) < SALIENT * total then
			-- No beat in there.
			s.confidence = max(0, s.confidence - CONF_STEP / 2)
			return
		end

		-- Refine the period at four beats, where it's four times as precise.
		local at = floor(4 * lag + 0.5)
		local peak = acf[at]
		for l = at - 2, at + 2 do
			if acf[l] > peak then
				peak, at = acf[l], l
			end
		end
		local period = fold_period((at + peak_offset(acf[at - 1], peak, acf[at + 1])) / 4 * TICK)
		-- A period right at the edge of the octave lands on the other side
		-- at the next check, and the strokes would double. So stay with the
		-- current beat, unless that one has left the octave for good.
		local least = s.calm and FOLD_CALM or FOLD
		if s.beat > 0 and (s.beat < least / FOLD_SLACK or s.beat >= 2 * least * FOLD_SLACK) then
			s.beat = fold_period(s.beat)
		end
		if abs(2 * period - s.beat) < SAME * s.beat then
			period = 2 * period
		elseif abs(period / 2 - s.beat) < SAME * s.beat then
			period = period / 2
		end

		if s.beat == 0 or abs(period - s.beat) < SAME * s.beat then
			s.beat = s.beat == 0 and period or s.beat + (period - s.beat) * 0.4
			s.confidence = min(1, s.confidence + CONF_STEP)
			s.rival_count = 0
		elseif best > MARGIN * current_score() then
			-- Another tempo fits much better. It takes over if it lasts.
			s.confidence = max(0, s.confidence - CONF_STEP / 2)
			if abs(period - s.rival) < SAME * s.rival then
				s.rival_count = s.rival_count + 1
			else
				s.rival, s.rival_count = period, 1
			end
			if s.rival_count >= RIVAL_WINS then
				s.beat, s.rival_count = period, 0
			end
		else
			-- The current beat fits about as well. Dense music has many
			-- periods that do; don't hop between them.
			s.confidence = min(1, s.confidence + CONF_STEP)
			s.rival_count = 0
		end

		-- Phase: the part of the beat that collects the most flux is the beat.
		local ticks = s.beat / TICK
		for i = 1, PHASES do
			phases[i] = 0
		end
		for t = 1, FLUX_LEN do
			local part = floor((FLUX_LEN - t) % ticks / ticks * PHASES) % PHASES + 1
			phases[part] = phases[part] + wave[t]
		end
		local most, part = 0, 1
		for i = 1, PHASES do
			if phases[i] > most then
				most, part = phases[i], i
			end
		end
		local shift = peak_offset(phases[(part - 2) % PHASES + 1], most, phases[part % PHASES + 1])
		local ago = (part - 0.5 + shift) / PHASES * ticks
		s.beat_at = s.played - ago * TICK
	end

	local function thump(strength)
		s.thump = max(s.thump, strength)
	end

	-- The big jelly strokes, and the small ones answer a moment later.
	local function push_off(strength, push)
		stroke(s.hero, strength, push)
		local period = s.beat > 0 and s.beat or 1.2
		for _, j in ipairs(s.company) do
			j.due = s.time + period * (0.35 + 0.3 * hash(j.seed, 10))
		end
	end

	-- Thumps on the beats of the tempo, so the jelly also glows where no
	-- kick was found, and strokes on them.
	local function predict_beat()
		if s.beat <= 0 then
			return
		end
		local beats = (s.played + LEAD - s.beat_at) / s.beat
		local phase = beats - floor(beats)
		-- The phase wraps on a beat. It can also wrap when the tempo was
		-- just re-read, so require most of a beat since the last one. The
		-- phase is followed also while the beat is unsure, so the first
		-- beat after that lands where it should.
		-- Not in silence: the tempo is trusted for seconds after the sound
		-- has stopped, and the bell would go on pulsing.
		local sound = s.quiet < SILENCE_STOP
		if sound and s.confidence >= SURE and phase < s.beat_phase and s.played - s.predicted_at > 0.6 * s.beat then
			s.predicted_at = s.played
			thump(BEAT_THUMP * s.confidence)
			s.beats = s.beats + 1
			if s.time - s.hero.stroke_at >= LEAST_GAP then
				if s.burst > 0 then
					-- The strokes of a drop: full ones, on the beat.
					s.burst = s.burst - 1
					push_off(1)
				else
					local weak = 60 / s.beat > ACCENT and s.beats % 2 == 0
					local strength = 0.7 + 0.3 * s.loud
					push_off(strength * (weak and WEAK or 1), strength)
				end
			end
		end
		s.beat_phase = phase
	end

	-- Strokes without a beat: on kicks while the tempo is unsure, slow ones
	-- to music without drums, and the burst of a drop.
	local function free_strokes()
		local since = s.time - s.hero.stroke_at
		if s.quiet >= SILENCE_STOP then
			s.burst = 0 -- the drop is over
		elseif s.burst > 0 and s.confidence < SURE and since >= BURST_GAP then
			s.burst = s.burst - 1
			push_off(1)
		elseif s.confidence < SURE and since >= IDLE_GAP then
			push_off(IDLE_STRENGTH)
		end
	end

	-- Finds kick, snare and hi-hat as rises, not levels, so a loud bass line
	-- doesn't hide the kicks.
	local function detect_hits(bands)
		local prev = s.prev
		local flux = 0
		if s.has_prev then
			local onsets = s.onsets
			for part, o in ipairs(onsets) do
				local rise = 0
				for i = o.from, o.to do
					rise = rise + max(0, bands[i] - prev[i])
				end
				flux = flux + rise * FLUX_WEIGHT[part]
				local threshold = max(o.mean + o.k * o.dev, o.floor)
				o.over = rise / threshold
				o.mean = o.mean * 0.92 + rise * 0.08
				o.dev = o.dev * 0.92 + abs(rise - o.mean) * 0.08
			end
			local kick, snare, hat = onsets[1], onsets[2], onsets[3]
			for part, o in ipairs(onsets) do
				local hit = o.over > 1 and o.since + 1 >= o.gap
				if o == hat then
					-- A snare is noise from the mids up, so highs that rise
					-- right after one are not a hi-hat.
					hit = hit and snare.since > HAT_WAIT
				end
				o.since = hit and 0 or o.since + 1
				if hit and s.mute <= 0 then
					-- Rate the hit against the recent ones, or every kick
					-- looks hard.
					local usual = s.typical[part]
					local strength = HIT_TYPICAL
					if usual > 0 then
						strength = min(1, HIT_TYPICAL * o.over / usual)
						s.typical[part] = usual + (o.over - usual) * 0.2
					else
						s.typical[part] = o.over
					end
					if o == kick then
						-- A ring of light runs down the bell.
						s.kick_at = s.played
						thump(strength)
						if s.confidence < SURE and s.time - s.hero.stroke_at >= KICK_GAP then
							push_off(0.6 + 0.4 * strength)
						end
					elseif o == snare then
						-- Light runs down the tentacles, one half of them at
						-- a time.
						s.snare_at, s.snare_side = s.played, 1 - s.snare_side
						s.snap = max(s.snap, strength)
						-- Sometimes the highs of a snare rise a tick before
						-- its mids. Take that hi-hat back.
						if s.played - s.hat_at < (HAT_WAIT + 0.5) * TICK then
							s.hat_count, s.hat_at = s.hat_count - 1, -huge
						end
					else
						s.hat_count, s.hat_at, s.hat_strength = s.hat_count + 1, s.played, strength
					end
				end
			end
		end
		s.has_prev = true
		for i = 1, BANDS do
			prev[i] = bands[i]
		end
		s.flux_head = s.flux_head % FLUX_LEN + 1
		s.flux[s.flux_head] = flux
	end

	-- Finds drops in the raw energy. A drop makes the jelly bloom.
	local function detect_drop(energy)
		if energy < SILENCE then
			s.quiet = s.quiet + TICK
		else
			-- A shorter silence is a break, and the music coming back after
			-- it can be a drop.
			if s.quiet >= NEW_TRACK then
				forget_tempo()
				s.heard = 0
			end
			s.quiet = 0
			if s.heard == 0 then
				-- A track that starts out of silence is no drop.
				s.energy_fast, s.energy_slow = energy, energy
				s.energy_mid, s.energy_long, s.low, s.loud_part = energy, energy, 0, false
			end
			s.heard = s.heard + TICK
		end
		s.energy_fast = s.energy_fast + (energy - s.energy_fast) * K_FAST
		-- During warm-up the long average follows as fast as the short one.
		s.energy_slow = s.energy_slow + (energy - s.energy_slow) * (s.heard < DROP_WARMUP and K_FAST or K_SLOW)
		local warm = s.heard < DROP_WARMUP
		s.energy_mid = s.energy_mid + (energy - s.energy_mid) * (warm and K_FAST or K_MID)
		s.energy_long = s.energy_long + (energy - s.energy_long) * (warm and K_FAST or K_LONG)
		local long = max(s.energy_long, SILENCE)
		s.swell = max(-1, min(1, (s.energy_mid / long - 1) * 2.5))
		-- Only the start of a loud part counts.
		local lift = not s.loud_part and s.energy_mid > LIFT_LOUD * long
		if lift then
			s.loud_part = true
		elseif s.energy_mid < long then
			s.loud_part = false
		end
		if s.energy_fast < LIFT_LOW * long then
			s.low = s.low + TICK
		elseif s.energy_fast > LIFT_BACK * long then
			lift = lift or s.low >= LIFT_BREAK
			s.low = 0
		end
		local jump = s.energy_fast > DROP_RATIO * s.energy_slow or lift
		jump = jump and s.energy_fast > DROP_FLOOR
		if jump and not warm and s.played - s.drop_at > DROP_GAP then
			s.drop_at = s.played
			s.hero.twirl_at = s.time
			-- With a beat to go by, the next beats are full strokes. Without
			-- one it pushes off right away and a few times after that.
			if s.confidence >= SURE then
				s.burst = BURST + 1
			else
				s.burst = BURST
				push_off(1)
			end
		end
		local age = s.played - s.drop_at
		if age < 0 or age > DROP_LIFE then
			s.drop = 0
		elseif age < DROP_RISE then
			s.drop = age / DROP_RISE
		else
			s.drop = exp(-(age - DROP_RISE) / DROP_FADE)
		end
	end

	-- cliamp smooths the bands and hands over their state at the end of a
	-- frame, with a faster attack than release. These are its two rates.
	local EASE_UP, EASE_DOWN = 34, 10

	-- The bands at share `after` of the way through a frame of span seconds.
	local function between(bands, after, span)
		local up = (1 - exp(-EASE_UP * after * span)) / (1 - exp(-EASE_UP * span))
		local down = (1 - exp(-EASE_DOWN * after * span)) / (1 - exp(-EASE_DOWN * span))
		local from, mid = s.last_bands, s.mid_bands
		for i = 1, BANDS do
			local change = bands[i] - from[i]
			mid[i] = from[i] + change * (change > 0 and up or down)
		end
		return mid
	end

	-- One tick of playback.
	local function step(bands)
		s.hush, s.slow = 1, 0
		s.loud = s.loud + (track_levels(bands) - s.loud) * K_LOUD
		s.played, s.time = s.played + TICK, s.time + TICK
		if not s.playing then
			-- The bands rise out of the break. That is no drum hit.
			s.has_prev, s.mute, s.playing = false, MUTE, true
		end
		s.mute = max(0, s.mute - TICK)
		s.thump, s.snap = s.thump - s.thump * K_THUMP, s.snap - s.snap * K_SNAP
		detect_hits(bands)
		predict_beat()
		s.since_tempo = s.since_tempo + 1
		if s.since_tempo >= TEMPO_EVERY then
			s.since_tempo = 0
			estimate_tempo()
		end
		local sum = 0
		for i = 1, BANDS do
			sum = sum + bands[i]
		end
		detect_drop(sum / BANDS)
		update_calm((bands[BANDS - 2] + bands[BANDS - 1] + bands[BANDS]) / 3, sum / BANDS)
		free_strokes()
		swim(true)
	end

	-- The last tick of a frame gets the bands as cliamp gave them, the ticks
	-- before it get the bands on the way there. missed is the playback no
	-- frame was rendered for, in seconds.
	function play(bands, steps, missed)
		-- A NaN or an infinity would spread through the levels into every
		-- color. NaN fails both comparisons.
		local clean = s.clean
		for i = 1, BANDS do
			local b = bands[i]
			clean[i] = b > -huge and b < huge and b or 0
		end
		bands = clean
		-- The music played on through the gap. The clock and the onset
		-- history skip it too, or the beats are counted from where they were
		-- and the jelly strokes between them for a few seconds.
		local skipped = floor(missed / TICK + 0.5)
		s.played = s.played + skipped * TICK
		for _ = 1, min(skipped, FLUX_LEN) do
			s.flux_head = s.flux_head % FLUX_LEN + 1
			s.flux[s.flux_head] = 0
		end
		local last = s.last_bands
		if not s.playing then
			-- Nothing to ease from after a break.
			for i = 1, BANDS do
				last[i] = bands[i]
			end
		end
		for i = 1, steps - 1 do
			step(between(bands, i / steps, steps * TICK))
		end
		step(bands)
		for i = 1, BANDS do
			last[i] = bands[i]
		end
	end

	-- In a pause everything slows down to a stop within HUSH seconds, and
	-- then the picture stands still. cliamp redraws a paused plugin only
	-- every 1.5 s, so anything that kept moving would jump.
	local HUSH = 1

	-- One tick of a pause. Returns whether anything moved.
	function rest()
		s.playing = false
		if s.hush <= 0 then
			return false
		end
		s.hush = max(0, s.hush - TICK / HUSH)
		s.slow = s.slow + TICK * s.hush * s.hush
		if s.slow < TICK then
			return true
		end
		s.slow = s.slow - TICK
		s.time = s.time + TICK
		s.thump, s.snap = s.thump - s.thump * K_THUMP, s.snap - s.snap * K_SNAP
		swim(false)
		return true
	end
end

-- Drawing ----------------------------------------------------------------

local draw, resize, clear
local lod = 1 -- level of detail: 1 draws everything, higher numbers less

do
	-- The camera looks down on the jelly a little, so the rings of the bell
	-- are ellipses and its top shows.
	local PITCH = 0.32
	local CP, SP = cos(PITCH), sin(PITCH)

	-- Bell radii the panel is high: the whole jelly in a tall panel, only
	-- the bell and the start of its tentacles in a flat one.
	local TALL, FLAT = 4.1, 2
	local WIDE = 3.4 -- and wide, at least

	-- Grid of the bell, by lod: points around it and rings from apex to rim.
	local AROUND = { 48, 40, 32, 24 }
	local LATITUDES = { 12, 10, 8, 7 }
	local MERIDIANS = { 16, 10, 8, 8 }
	local GLITTER = { 420, 320, 220, 120 }
	local SNOW_SHARE = { 1, 0.75, 0.5, 0.3 }
	local MAX_SNOW = 400

	-- What the pulse of the beat does: brighter lines and more glow.
	local EDGE_PUMP = 1.5
	local GLOW_PUMP = 1.6
	local KICK_FLASH = 0.15 -- s the whole bell is brighter after a kick
	local SNARE_FLASH = 0.25 -- and the arms and the core after a snare
	local GLOW_RING = 0.12 -- glow one ring of the bell adds
	-- Glow of the outline of the bell seen from the side, and its pink.
	local SIDE_GLOW, SIDE_CORE = 0.45, 0.25
	local CORE_GLOW = 0.5

	local KICK_RUN = 0.35 -- s the light of a kick takes from the apex to the rim
	local SNARE_RUN = 0.7 -- and that of a snare down a tentacle
	local FLASH = 0.15 -- s a hi-hat lights the glitter
	local STREAK = 0.08 -- s of motion the snow is smeared over

	-- Braille bit of each dot in a cell, row by row.
	local DOT = { 1, 8, 2, 16, 4, 32, 64, 128 }

	local GLYPH = {}
	local HAS = {} -- HAS[mask * 8 + k]: does a cell with these dots have dot k?
	for mask = 0, 255 do
		GLYPH[mask] = string.char(0xE2, 0xA0 + floor(mask / 64), 0x80 + mask % 64)
		for k, bit in ipairs(DOT) do
			HAS[mask * 8 + k] = mask % (2 * bit) >= bit
		end
	end

	-- Fixed places of the glitter on the bell and of the snow in the water.
	local glitter_f, glitter_a = {}, {}
	for g = 1, GLITTER[1] do
		glitter_f[g], glitter_a[g] = sqrt(hash(g, 30)) * 0.95, hash(g, 31) * TAU
	end
	local snow_u, snow_v, snow_d, snow_big = {}, {}, {}, {}
	for i = 1, MAX_SNOW do
		snow_u[i], snow_v[i] = hash(i, 32), hash(i, 33)
		snow_d[i] = 0.25 + 0.7 * hash(i, 34) ^ 2
		snow_big[i] = hash(i, 35) < 0.04
	end

	-- Per cell: its dots, its color and the level of that color. glow and
	-- pink are the background of each row as difference arrays, with one
	-- entry more than the row has cells.
	local dots, inks, levels, glow, pink = {}, {}, {}, {}, {}
	-- Lookup from dot column x and dot row y to the cell and the dot in it.
	local cell_x, dot_x, cell_y, dot_y = {}, {}, {}, {}
	local out, chunks = {}, {}
	local CHUNK = 1000
	local BLANK = {} -- BLANK[n] is n empty cells

	-- Per-frame state.
	local w, h, cols, rows -- panel size in dots and in cells
	local half_w, mid_y, unit -- where the middle of the bell goes, bell radius in dots
	local thump, snap

	-- Scratch: the grid of the bell on the panel, and depth towards the
	-- camera per point, -1 at the back to 1 at the front.
	local gx, gy, gz = {}, {}, {}
	local px, py = {}, {}

	function clear()
		for i = 1, rows * cols do
			dots[i], inks[i], levels[i] = 0, 0, -huge
		end
		for i = 1, rows * (cols + 1) do
			glow[i], pink[i] = 0, 0
		end
	end

	function resize(lines, columns)
		cols, rows, w, h = columns, lines, columns * 2, lines * 4
		for k = #BLANK + 1, cols do
			BLANK[k] = string.rep(GLYPH[0], k)
		end
		clear()
		for x = 0, w - 1 do
			cell_x[x], dot_x[x] = floor(x / 2), x % 2
		end
		for y = 0, h - 1 do
			cell_y[y], dot_y[y] = floor(y / 4) * cols + 1, y % 4 * 2 + 1
		end
		-- A flat panel zooms in on the bell, a tall one shows it all.
		local tall = max(0, min(1, (lines - 8) / 20))
		unit = max(1, min(w / WIDE, h / (FLAT + (TALL - FLAT) * tall)))
		half_w = w / 2
		mid_y = unit * (0.3 + HEIGHT + 0.25 * tall)
		s.view_half, s.view_up, s.view_down = half_w / unit, mid_y / unit, (h - mid_y) / unit
	end

	-- Draws a line between two points on the panel, in dots. It is clipped
	-- to the panel first, so a long line only costs its visible part.
	local function seg(x0, y0, x1, y1, ink, level)
		local dx, dy = x1 - x0, y1 - y0
		local t0, t1 = 0, 1
		if dx > 0 then
			t0, t1 = max(t0, -x0 / dx), min(t1, (w - 0.001 - x0) / dx)
		elseif dx < 0 then
			t0, t1 = max(t0, (w - 0.001 - x0) / dx), min(t1, -x0 / dx)
		elseif not (x0 >= 0 and x0 < w) then
			return
		end
		if dy > 0 then
			t0, t1 = max(t0, -y0 / dy), min(t1, (h - 0.001 - y0) / dy)
		elseif dy < 0 then
			t0, t1 = max(t0, (h - 0.001 - y0) / dy), min(t1, -y0 / dy)
		elseif not (y0 >= 0 and y0 < h) then
			return
		end
		if not (t0 <= t1) then
			return
		end
		x0, y0 = x0 + dx * t0, y0 + dy * t0
		dx, dy = dx * (t1 - t0), dy * (t1 - t0)
		local steps = floor(max(abs(dx), abs(dy))) + 1
		dx, dy = dx / steps, dy / steps
		for i = 0, steps do
			-- Rounding can still leave a point just off the panel.
			local x, y = x0 + dx * i, y0 + dy * i
			if x >= 0 and x < w and y >= 0 and y < h then
				local xi, yi = floor(x), floor(y)
				local c, k = cell_y[yi] + cell_x[xi], dot_y[yi] + dot_x[xi]
				local mask = dots[c]
				if not HAS[mask * 8 + k] then
					dots[c] = mask + DOT[k]
				end
				if level >= levels[c] then
					inks[c], levels[c] = ink, level
				end
			end
		end
	end

	local function dot(x, y, ink, level)
		if x >= 0 and x < w and y >= 0 and y < h then
			local xi, yi = floor(x), floor(y)
			local c, k = cell_y[yi] + cell_x[xi], dot_y[yi] + dot_x[xi]
			local mask = dots[c]
			if not HAS[mask * 8 + k] then
				dots[c] = mask + DOT[k]
			end
			if level >= levels[c] then
				inks[c], levels[c] = ink, level
			end
		end
	end

	-- The color of ramp at share f of the way along it, at level.
	local function ink(ramp, f, level)
		return (ramp - 1) * RAMP + floor(max(0, min(1, f)) * (STEPS - 1) + 0.5) * LIT + max(1, min(LIT, level))
	end

	-- Adds amount of glow to buf in the cells under the polygon in px, py
	-- (in dots). It is scanned row by row, so it has to be about convex.
	local function fill(buf, n, amount)
		if n < 3 or not glow_on then
			return
		end
		local top, foot = huge, -huge
		for k = 1, n do
			top, foot = min(top, py[k]), max(foot, py[k])
		end
		top, foot = top / 4, foot / 4
		for row = max(0, floor(top + 0.5)), min(rows - 1, floor(foot - 0.5)) do
			local y = (row + 0.5) * 4
			local left, right = huge, -huge
			local from_x, from_y = px[n], py[n]
			for k = 1, n do
				local to_x, to_y = px[k], py[k]
				if (from_y <= y) ~= (to_y <= y) then
					local x = from_x + (to_x - from_x) * (y - from_y) / (to_y - from_y)
					left, right = min(left, x), max(right, x)
				end
				from_x, from_y = to_x, to_y
			end
			local first, last = max(0, floor(left / 2 + 0.5)), min(cols - 1, floor(right / 2 - 0.5))
			if first <= last then
				local at = row * (cols + 1) + first + 1
				buf[at] = buf[at] + amount
				at = at + last - first + 1
				buf[at] = buf[at] - amount
			end
		end
	end

	-- put turns an offset from the middle of the thing being drawn into a
	-- place on the panel, and returns how far it is towards the camera.
	-- Everything is in perspective: a jelly that comes closer grows, and
	-- its near side is a bit larger than its far side. aim sets the thing.
	local base_x, base_y, base_z, base_k
	local function aim(x, y, z, depth)
		base_x, base_y, base_z, base_k = x - s.cam_x, y - s.cam_y, z, unit * depth * FOCAL
	end
	local function put(wx, wy, wz)
		local vy, vz = wy * CP + wz * SP, wz * CP - wy * SP
		local k = base_k / max(FOCAL / 4, FOCAL - base_z - vz)
		return half_w + (base_x + wx) * k, mid_y + (base_y + vy) * k, vz
	end

	-- Draws a chain as a line through its nodes.
	local function draw_rope(j, r, ramp, dim, lit_at)
		local x, y, z = r.x, r.y, r.z
		local n = r.n
		local loud = s.level[r.band]
		local x0, y0
		for i = 1, n do
			local x1, y1, front = put(x[i] - j.x, y[i] - j.y, z[i] - j.z)
			if i > 1 then
				local along = (i - 1) / (n - 1)
				local level = 4 + floor(1.2 * front / j.size + 1.5 * loud + 0.5 - 2.5 * along) - dim
				local color = ink(ramp, along, level)
				if lit_at and abs(along - lit_at) < 0.14 then
					color, level = ink(HOT, 0, LIT), LIT - dim
				end
				seg(x0, y0, x1, y1, color, level)
			end
			x0, y0 = x1, y1
		end
	end

	-- An oral arm: a ribbon of three strands that ruffle around the chain.
	local function draw_arm(j, r, k, ramp, dim)
		local x, y, z = r.x, r.y, r.z
		local n = r.n
		local time = s.time
		for strand = -1, 1 do
			local x0, y0
			for i = 1, n do
				local cx, cy, front = put(x[i] - j.x, y[i] - j.y, z[i] - j.z)
				-- Across the chain, from the node before to the one after.
				local a, b = max(1, i - 1), min(n, i + 1)
				local tx, ty = x[b] - x[a], y[b] - y[a]
				local len = sqrt(tx * tx + ty * ty) + 1e-9
				local along = (i - 1) / (n - 1)
				local width = 0.09 * j.size * k * (1 - 0.5 * along)
					* (0.6 + 0.4 * sin(i * 1.9 + time * 2.1 + strand * 2 + r.phase))
				local x1, y1 = cx - ty / len * width * strand, cy + tx / len * width * strand
				if i > 1 then
					local level = 4 + floor(front / j.size + 0.5) - (strand == 0 and 0 or 1) - dim
					seg(x0, y0, x1, y1, ink(ramp, along, level), 4 - dim)
				end
				x0, y0 = x1, y1
			end
		end
	end

	-- Four horseshoes inside the bell, around its axis, the way a moon jelly
	-- has them. Their glow is the pink in the middle.
	local function draw_core(j, bloom, lift)
		local c = j.c
		local y = -HEIGHT * 0.35 * (1 + STRETCH * c)
		local reach = 0.4 * (1 - SQUEEZE * c)
		-- In a bloom a level brighter, but not white: the horseshoes keep
		-- their shape against the pink glow.
		local level = 5 + lift + (bloom and 1 or 0) + floor(2 * s.level[1] + 0.5)
		for q = 0, 3 do
			local at = j.spin + j.twirl + (q + 0.5) * pi / 2
			local mx, mz = reach * cos(at), reach * sin(at)
			for loop = 0, 1 do
				local radius = (0.22 - 0.06 * loop) * (1 - 0.5 * SQUEEZE * c)
				local x0, y0
				for i = 0, 12 do
					-- The gap of the horseshoe faces the axis.
					local a = at + pi + 0.8 + i / 12 * (TAU - 1.6)
					local x1, y1 = put(orient(j, mx + radius * cos(a), y, mz + radius * sin(a)))
					if i > 0 then
						seg(x0, y0, x1, y1, ink(CORE, i / 12, level - loop), level - loop)
					end
					x0, y0 = x1, y1
					if loop == 0 then
						px[i + 1], py[i + 1] = x1, y1
					end
				end
			end
			fill(pink, 13, CORE_GLOW)
		end
	end

	-- Draws jelly j. dim takes that many levels off all its colors.
	local function draw_jelly(j, dim)
		aim(j.x, j.y, j.z, j.depth)
		local ox, oy = put(0, 0, 0)
		local size = j.size
		local k = base_k / (FOCAL - j.z)
		local reach = size * k * (TENTACLE_LEN * 1.25 + 1.5)
		if ox < -reach or ox > w + reach or oy < -reach or oy > h + reach then
			return
		end
		-- Far off it fades a little.
		dim = dim + (j.z < -1.2 and 1 or 0)
		local bloom = s.drop > 0.3
		local ramp = j.ramp == BELL and bloom and BLOOM or j.ramp
		local around, latitudes = AROUND[lod], LATITUDES[lod]
		local hero = j == s.hero
		if not hero then
			around, latitudes = floor(around / 2), floor(latitudes / 2)
		end

		-- The grid of the bell: latitude 0 is the apex, around wraps. gz is
		-- -1 at the back of the bell and 1 at its front.
		for row = 0, latitudes do
			local f = row / latitudes
			for m = 1, around do
				local x, y, front = put(orient(j, bell_point(j, f, (m - 1) / around * TAU)))
				local at = row * around + m
				gx[at], gy[at], gz[at] = x, y, front / size
			end
		end

		-- Only the big one reacts to the drums. A kick runs a ring of light
		-- from the apex down to the rim.
		local wave = hero and (s.played - s.kick_at) / KICK_RUN
		wave = wave and wave >= 0 and wave <= 1.1 and wave
		-- Right after it the whole bell is brighter, and so is a loud part
		-- of the track. A quiet part keeps the light it has.
		local pump = 0
		if hero then
			pump = floor(EDGE_PUMP * thump + 0.5) + max(0, floor(s.swell + 0.5))
			pump = pump + (s.played - s.kick_at < KICK_FLASH and 3 or 0)
		end
		-- In a bloom the lines light up, so they stand out from the green
		-- glow behind them.
		local back = 0
		if hero and bloom then
			pump, back = pump + 2, 1
		end

		-- Glow first: each ring of the bell adds some, so it is densest in
		-- the middle and fades out to the rim.
		for row = 2, latitudes, 2 do
			for m = 1, around do
				local at = row * around + m
				px[m], py[m] = gx[at], gy[at]
			end
			fill(glow, around, GLOW_RING * (hero and 2 or 0.8))
		end
		-- From the side the rings are thin and hardly add any glow, so the
		-- bell would go dark. Its outline makes up for that, the more the
		-- closer it comes to a side view. Seen as usual or from above it
		-- adds nothing.
		if hero then
			local _, _, depth = put(orient(j, 0, -1, 0))
			local side = max(0, 1 - abs(depth) / (size * SP))
			if side > 0 then
				local n = 0
				for row = 0, latitudes do
					local left, right = row * around + 1, row * around + 1
					for m = 2, around do
						local at = row * around + m
						if gx[at] < gx[left] then
							left = at
						elseif gx[at] > gx[right] then
							right = at
						end
					end
					n = n + 1
					px[n], py[n] = gx[left], gy[left]
					px[2 * (latitudes + 1) - n + 1], py[2 * (latitudes + 1) - n + 1] = gx[right], gy[right]
				end
				n = 2 * (latitudes + 1)
				fill(glow, n, SIDE_GLOW * side)
				-- The gonads sit in the upper half, so the pink goes there.
				local half = floor(latitudes / 2) + 1
				for i = 1, half do
					px[half + i], py[half + i] = px[n - half + i], py[n - half + i]
				end
				fill(pink, 2 * half, SIDE_CORE * side)
			end
		end

		-- Tentacles and arms behind the bell are drawn before it, but colors
		-- go by level anyway, so the order only matters for ties.
		local snare = hero and snap > 0.1 and (s.played - s.snare_at) / SNARE_RUN
		snare = snare and snare >= 0 and snare <= 1.1 and snare
		for i, r in ipairs(j.tentacles) do
			if not r.fresh then
				local lit = snare and i % 2 == s.snare_side and snare
				draw_rope(j, r, hero and TENTACLE or SMALL, dim, lit)
			end
		end
		-- A snare also lights the arms and the core for a moment.
		local lift = hero and s.played - s.snare_at < SNARE_FLASH and 1 or 0
		for _, r in ipairs(j.arms) do
			if not r.fresh then
				draw_arm(j, r, k, hero and ARM or SMALL, dim - lift)
			end
		end
		if hero then
			draw_core(j, bloom, lift)
		end

		-- Every third ring of the grid, and the rim. Their back half is
		-- faint, so the front reads as glass in front of it.
		for row = 2, latitudes do
			local rim = row == latitudes
			if rim or row % 3 == 0 or not hero then
				local f = row / latitudes
				local base = 3 + pump + (rim and 1 or 0) - dim
				for m = 1, around do
					local a = row * around + m
					local b = row * around + m % around + 1
					local front = (gz[a] + gz[b]) / 2
					if front > 0 then
						local level = base + floor(1.5 * front + 0.5)
						seg(gx[a], gy[a], gx[b], gy[b], ink(ramp, f, level), level)
					elseif rim or front > -0.6 then
						local level = (rim and 2 or 1) + back - dim
						seg(gx[a], gy[a], gx[b], gy[b], ink(ramp, f, level), level)
					end
				end
			end
		end
		-- The ring of light of the kick, with a fainter one trailing it. It
		-- is a ring of its own, not one of the grid, so it runs smoothly.
		for trail = 0, wave and 1 or -1 do
			local f = wave - 0.07 * trail
			if f > 0.05 and f <= 1 then
				local x0, y0, z0
				for m = 0, around do
					local x, y, front = put(orient(j, bell_point(j, f, m / around * TAU)))
					if m > 0 then
						if front + z0 > 0 then
							local color = trail == 0 and ink(HOT, 0, LIT) or ink(ramp, f, LIT)
							seg(x0, y0, x, y, color, LIT - trail)
						else
							seg(x0, y0, x, y, ink(ramp, f, 3 - trail), 3 - trail)
						end
					end
					x0, y0, z0 = x, y, front
				end
			end
		end

		-- Radial canals from the apex to the rim, on the front.
		local every = max(1, floor(around / MERIDIANS[lod]))
		for m = 1, around, every do
			for row = 0, latitudes - 1 do
				local a, b = row * around + m, (row + 1) * around + m
				local front = (gz[a] + gz[b]) / 2
				if front > -0.15 then
					local level = 2 + pump + floor(1.5 * front + 0.5) - dim
					seg(gx[a], gy[a], gx[b], gy[b], ink(ramp, (row + 0.5) / latitudes, level), level)
				end
			end
		end

		-- Glitter: dots on the front of the bell that come and go, faster
		-- and more of them with the highs. A hi-hat lights them up.
		if not hero then
			return
		end
		local highs = (s.level[8] + s.level[9] + s.level[10]) / 3
		local flash = s.played - s.hat_at < FLASH and s.hat_strength or 0
		local share = 0.3 + 0.4 * highs
		local turn = floor(s.time * 7) + s.hat_count * 13
		for g = 1, GLITTER[lod] do
			if hash(g + turn * 0.731, 36) < share then
				local f = glitter_f[g]
				local x, y, front = put(orient(j, bell_point(j, f, glitter_a[g])))
				if front > 0 then
					if hash(g, 37 + s.hat_count % 5) < flash * 0.9 then
						dot(x, y, ink(HOT, 0, LIT), LIT)
					else
						dot(x, y, ink(ramp, f, 3 + pump), 3 + pump)
					end
				end
			end
		end
	end

	-- The rings of water the strokes leave behind: dotted ellipses that
	-- sink away from the bell and widen, tilted like the bell was.
	local function draw_rings()
		for _, ring in ipairs(s.rings) do
			local back, radius, left = ring_state(s.time - ring.at)
			if back then
				local size = ring.size
				back = back * size
				aim(ring.x + ring.dx * back, ring.y + ring.dy * back, ring.z + ring.dz * back, ring.depth)
				local level = floor(1 + 2.5 * left * ring.strength * (ring.depth == 1 and 1 or 0.5))
				local color = ink(BELL, 1, level)
				local x0, y0
				for i = 0, 36 do
					local a = i / 36 * TAU
					local x1, y1 = put(orient(ring, radius * cos(a), 0, radius * sin(a)))
					if i % 2 == 0 and i > 0 then
						seg(x0, y0, x1, y1, color, level)
					end
					x0, y0 = x1, y1
				end
			end
		end
	end

	-- Marine snow: specks at different depths that drift down and slide by
	-- as the camera moves. Fast moves smear them.
	local function draw_snow()
		local n = floor(min(MAX_SNOW, cols * rows / 10) * SNOW_SHARE[lod])
		local pad = 4
		local tw, th = w + 2 * pad, h + 2 * pad
		local flash = s.played - s.hat_at < FLASH and 1 or 0
		for i = 1, n do
			local d = snow_d[i]
			local k = unit * d
			local x = (snow_u[i] * tw - s.cam_x * k) % tw - pad
			local y = (snow_v[i] * th - s.cam_y * k + s.flow * 0.06 * k) % th - pad
			local level = 1 + floor(d * 2.5)
			local twinkle = flash > 0 and hash(i, s.hat_count % 17 + 40) < 0.25
			if twinkle then
				level = level + 2
			end
			local color = ink(SNOW, snow_u[i], level)
			if snow_big[i] then
				dot(x - 1, y, color, level)
				dot(x + 1, y, color, level)
				dot(x, y - 1, color, level)
				dot(x, y + 1, color, level)
			end
			local sx, sy = s.cam_vx * k * STREAK, s.cam_vy * k * STREAK
			if sx * sx + sy * sy > 1 then
				seg(x, y, x + sx, y + sy, color, level)
			else
				dot(x, y, color, level)
			end
		end
	end

	-- Turns the cells into lines of colored Braille. A cell without dots
	-- doesn't switch the foreground color; only its glow shows. The frame is
	-- joined in chunks because the Lua stack limits how many strings one
	-- concat takes.
	local function encode()
		local bloom = s.drop > 0.3
		local ramp = bloom and GLOW_BLOOM or GLOW
		-- A loud part of the track makes it glow more.
		local gain = (1 + GLOW_PUMP * thump) * (1 + 0.4 * max(0, s.swell))
		local n, c, d, joined = 0, 0, 0, 0
		for row = 1, rows do
			local color, lit, sum_a, sum_b = 0, 0, 0, 0
			-- Most cells are empty and keep the glow of the one before.
			-- Those go out in runs.
			local blank = 0
			for _ = 1, cols do
				c, d = c + 1, d + 1
				local mask, more_a, more_b = dots[c], glow[d], pink[d]
				if mask == 0 and more_a == 0 and more_b == 0 then
					blank = blank + 1
				else
					if blank > 0 then
						n = n + 1
						out[n] = BLANK[blank]
						blank = 0
					end
					if more_a ~= 0 or more_b ~= 0 then
						glow[d], pink[d] = 0, 0
						sum_a, sum_b = sum_a + more_a, sum_b + more_b
						local a = floor(min(1, sum_a * gain) * GLOW_LEVELS + 0.5)
						local b = floor(min(1, sum_b * gain) * CORE_LEVELS + 0.5)
						local key = a * (CORE_LEVELS + 1) + b
						if key ~= lit then
							n = n + 1
							out[n] = ramp[key]
							lit = key
						end
					end
					if mask ~= 0 then
						-- The cell is read, so it is cleared for the next
						-- frame right here.
						local i = inks[c]
						dots[c], levels[c] = 0, -huge
						if i ~= color then
							-- Two colors can share a sequence.
							if COLOR[i] ~= COLOR[color] then
								n = n + 1
								out[n] = COLOR[i]
							end
							color = i
						end
					end
					n = n + 1
					out[n] = GLYPH[mask]
					if n >= CHUNK then
						joined = joined + 1
						chunks[joined] = table.concat(out, "", 1, n)
						n = 0
					end
				end
			end
			if blank > 0 then
				n = n + 1
				out[n] = BLANK[blank]
			end
			d = d + 1
			glow[d], pink[d] = 0, 0
			if color ~= 0 or lit ~= 0 then
				n = n + 1
				out[n] = RESET
			end
			if row < rows then
				n = n + 1
				out[n] = "\n"
			end
		end
		joined = joined + 1
		chunks[joined] = table.concat(out, "", 1, n)
		return table.concat(chunks, "", 1, joined)
	end

	-- encode leaves the cells empty for the next frame. A draw that was
	-- cut off didn't get there, so then they are cleared here.
	function draw(fresh)
		if fresh then
			clear()
		end
		thump, snap = min(1.5, s.thump * PULSE), min(1.5, s.snap * PULSE)
		draw_snow()
		-- The small ones are further back.
		for _, j in ipairs(s.company) do
			draw_jelly(j, 2)
		end
		draw_rings()
		draw_jelly(s.hero, 0)
		return encode()
	end
end

-- Plugin -----------------------------------------------------------------

local FRAME = 0.05 -- assumed time between two frames when the clock is no help
local MAX_GAP = 0.25 -- a longer wait than this is a break, not a slow frame
local MAX_STEPS = 8 -- a slow frame is made up for, up to 200 ms
-- In a pause cliamp renders every 50 ms while its bands fall, then every
-- 1.5 s, or every 200 ms while something else is going on, like a status
-- message. The jelly slows down to a stop in that time, at most this far
-- per frame.
local PAUSE_GAP, PAUSE_STEPS = 0.25, 10
local DRAW_GAP = 0.04 -- s between two draws

-- cliamp gives render 50 ms and keeps the old frame if it takes longer. Two
-- draws in a row slower than SLOW drop a level of detail, a draw faster than
-- SWIFT brings one back. A big panel never draws that fast, so there a level
-- comes back after STEADY draws in a row that were not slow. If that level
-- turns out too slow again, the next try waits twice as long, up to a minute.
local SLOW, SWIFT = 0.03, 0.012
local MAX_LOD = 4
local STEADY, MAX_STEADY = 40, 1200

local last_at, last_frame, backlog = nil, nil, 0
local text, text_rows, text_cols -- the last frame drawn, and its size
local dirty, drawing, drawn_at, slow_draws = true, false, 0, 0
-- Draws in a row that were not slow, how many it takes to try more detail,
-- and whether the last change of the level was such a try.
local steady_draws, patience, tried = 0, STEADY, false

-- init keeps the level of detail: the terminal is still as fast or slow.
function p:init()
	reset()
	text_rows, text_cols = nil, nil
	last_at, last_frame, backlog, dirty = nil, nil, 0, true
	slow_draws = 0
end

function p:destroy()
	shown_at = -huge
end

function p:render(bands, frame, rows, cols)
	rows, cols = floor(rows), floor(cols)
	if rows < 1 or cols < 1 then
		return ""
	end

	local now = os.clock() -- wall time in cliamp's Lua VM
	shown_at = now
	local state = cliamp.player.state()
	-- The simulation needs to know how much the panel shows.
	if rows ~= text_rows or cols ~= text_cols then
		resize(rows, cols)
		text, text_rows, text_cols = nil, rows, cols
	end
	if state == "stopped" then
		s.playing, last_at = false, nil
		s.quiet = huge -- whatever plays next is another track
	elseif state == "paused" or frame ~= last_frame then
		-- cliamp also renders between its ticks, on a key press for
		-- example. The bands are only new when the frame number is. A pause
		-- holds the frame number.
		local dt = last_at and now - last_at or FRAME
		local most, missed = MAX_STEPS, 0
		if state == "paused" then
			dt, most = dt > 0 and min(dt, PAUSE_GAP) or FRAME, PAUSE_STEPS
		elseif dt <= 0 or dt > MAX_GAP then
			-- After a pause nothing was missed: the music stood still.
			if s.playing and dt > MAX_GAP then
				missed = dt - FRAME
			end
			dt = FRAME
			s.playing = false
		end
		last_at, last_frame = now, frame
		backlog = backlog + dt
		local steps = min(most, floor((backlog + 1e-6) / TICK))
		backlog = backlog - steps * TICK
		if backlog > TICK then
			backlog = 0
		end
		local moved = false
		if state == "paused" then
			for _ = 1, steps do
				moved = rest() or moved
			end
		elseif steps > 0 then
			play(bands, steps, missed)
			moved = true
		end
		dirty = dirty or moved
	end

	if theme_changed then
		text, theme_changed = nil, false
	end
	-- cliamp shows 20 frames a second, so drawing more often is wasted.
	if not text or dirty and now - drawn_at >= DRAW_GAP then
		local cut = drawing
		if cut then
			lod = min(MAX_LOD, lod + 1) -- cliamp cut the last draw off
		end
		drawing = true
		text = draw(cut)
		drawing = false
		local took = os.clock() - now
		slow_draws = took > SLOW and slow_draws + 1 or 0
		steady_draws = took > SLOW and 0 or steady_draws + 1
		if slow_draws > 1 and lod < MAX_LOD then
			lod, slow_draws = lod + 1, 0
			if tried then
				patience, tried = min(MAX_STEADY, 2 * patience), false
			end
		elseif took < SWIFT and lod > 1 then
			lod = lod - 1
		elseif steady_draws >= patience then
			steady_draws = 0
			if lod > 1 then
				lod, tried = lod - 1, true
			else
				patience, tried = STEADY, false -- full detail holds
			end
		end
		dirty, drawn_at = false, now
	end
	return text
end
