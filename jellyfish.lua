-- Jellyfish: a jellyfish that swims to the music, drawn with Braille dots.
-- It strokes on the kicks, but never faster than a real one would.

local p = plugin.register({
	name = "Jellyfish",
	type = "visualizer",
	version = "0.1.0",
	description = "A jellyfish that swims to the beat",
})

local abs, floor, max, min = math.abs, math.floor, math.max, math.min
local sin, cos, exp, sqrt = math.sin, math.cos, math.exp, math.sqrt
local pi, huge = math.pi, math.huge
local TAU = 2 * pi

local BANDS = 10

-- Simulation step in seconds. Independent of how often cliamp calls render.
local TICK = 0.025

local SILENCE_STOP = 0.5 -- s of silence before the jelly stops swimming

-- Colors -----------------------------------------------------------------

local RESET = "\27[0m"

-- A color is a ramp, a step along it and a level of light. The ramps run
-- between two colors: the bell from its top to its rim, a tentacle from its
-- root to its tip. Levels 1 to 6 go from faint to full, LIT is lightened
-- towards white. A cell keeps the color of the brightest dot drawn into it.
local BELL, CORE, ARM, TENTACLE, SNOW = 1, 2, 3, 4, 5
local STEPS, LIT = 8, 7
local RAMP = STEPS * LIT

local COLOR = {} -- escape sequence per color

do
	-- Shades from faint to full, as the share of the color. The background
	-- is taken to be black.
	local SHADES = { 0.16, 0.28, 0.42, 0.6, 0.8, 1 }

	-- Sampled from the video the plugin is based on.
	local PALETTE = {
		top = { 0x5a, 0xd8, 0xff },
		rim = { 0x9a, 0x6b, 0xff },
		core = { 0xff, 0x5f, 0xa8 },
		tentacle = { 0xc4, 0xf4, 0xff },
	}

	-- Ends of each ramp.
	local ENDS = {
		[BELL] = { "top", "rim" },
		[CORE] = { "core", "rim" },
		[ARM] = { "core", "rim" },
		[TENTACLE] = { "tentacle", "rim" },
		[SNOW] = { "tentacle", "top" },
	}

	local function fg(c, level)
		local shade, white = SHADES[min(level, 6)], level == LIT and 0.5 or 0
		local ch = {}
		for i = 1, 3 do
			local v = c[i] * shade
			ch[i] = floor(v + (255 - v) * white + 0.5)
		end
		return string.format("\27[38;2;%d;%d;%dm", ch[1], ch[2], ch[3])
	end

	for ramp, ends in ipairs(ENDS) do
		local a, b = PALETTE[ends[1]], PALETTE[ends[2]]
		for step = 0, STEPS - 1 do
			local t = step / (STEPS - 1)
			local c = { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t }
			for level = 1, LIT do
				COLOR[(ramp - 1) * RAMP + step * LIT + level] = fg(c, level)
			end
		end
	end
end

local TENTACLES = 16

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

-- x and y are in bell radii, size scales the whole jelly.
local function new_jelly(seed, size, tentacles, nodes)
	local j = {
		seed = seed,
		size = size,
		x = 0,
		y = 0,
		vx = 0,
		vy = 0,
		heading = 0,
		ch = 1, -- cos and sin of the heading
		sh = 0,
		spin = hash(seed, 1) * TAU,
		stroke_at = -huge,
		peak = 0, -- squeeze at the end of the contraction
		from = 0, -- and at its start
		c = 0, -- squeeze now, about 0..1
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
		clock = 0, -- s of playback; stands still while paused
		time = 0, -- s of everything, also pauses
		loud = 0, -- overall level, smoothed, 0..1
		playing = false,
		mute = 0, -- s left in which hits are ignored
		has_prev = false,
		last_kick = -huge,

		quiet = SILENCE_STOP, -- s of silence

		-- thump is the pulse of the kicks: it jumps on one and decays right
		-- away.
		thump = 0,

		kick_at = -huge,
		kick_strength = 0,

		-- Range of each band. Starts inverted, so the first frame sets it.
		band_min = filled(BANDS, 1),
		band_max = filled(BANDS, 0),
		level = filled(BANDS, 0), -- each band within its range, smoothed
		prev = filled(BANDS, 0),
		typical = 0, -- usual strength of a kick
		last_bands = filled(BANDS, 0), -- the bands of the previous frame
		mid_bands = filled(BANDS, 0),

		-- A kick is a rise over bands from..to that tops mean + k * deviation
		-- of the recent rises, and floor. gap is the least distance between
		-- two kicks in ticks: 240 a minute.
		kick = { from = 1, to = 3, k = 2.0, floor = 0.05, gap = 10, mean = 0.03, dev = 0.02, since = 10 },

		-- The camera follows the jelly. Its speed smears the snow.
		cam_x = 0,
		cam_y = 0,
		cam_vx = 0,
		cam_vy = 0,
		pace = 0, -- how fast the jelly rises, averaged over a few strokes

		-- What the panel shows, in bell radii: half its width, and how far
		-- it reaches above and below the middle of the bell.
		view_half = 2,
		view_up = 1,
		view_down = 3,

		rings = {}, -- the vortex rings the strokes leave behind
		ring_count = 0,
	}
	for i = 1, 6 do
		s.rings[i] = { at = -huge }
	end

	s.jelly = new_jelly(1, 1, TENTACLES, TENTACLE_NODES)
end

reset()

-- Swimming -------------------------------------------------------------

-- stroke makes the jelly push off, swim moves it by a tick.
local stroke, swim, bell_point, ring_state

do
	local CONTRACT, RELAX = 0.3, 0.8 -- s of a stroke
	local OVERSHOOT = 0.12 -- how far the bell flares out while it relaxes
	local THRUST = 6 -- bell radii/s² while it contracts
	local DRAG = 2.2 -- per second
	local SINK = 0.18 -- bell radii/s² down when it doesn't swim
	local SPIN = 0.1 -- rad/s around its axis
	local TILT = 0.5 -- most it leans
	local K_HEAD = 1 - exp(-1.2 * TICK)
	local K_CAM_Y, K_CAM_X = 1 - exp(-2.4 * TICK), 1 - exp(-0.8 * TICK)
	local K_PACE = 1 - exp(-0.6 * TICK)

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
		if age < CONTRACT then
			local u = age / CONTRACT
			return j.from + (j.peak - j.from) * u * u * (3 - 2 * u)
		end
		local u = (age - CONTRACT) / RELAX
		if u >= 1 then
			return 0
		end
		return j.peak * (1 - u) * (1 - u) * (1 + 2 * u) - OVERSHOOT * j.peak * sin(pi * u)
	end

	-- A point on the surface of the bell at latitude f and angle a, in the
	-- body of j: before the heading, in its own bell radii.
	function bell_point(j, f, a)
		local c = j.c
		local t = f * (ARC + CURL * c)
		local r = (1 - SQUEEZE * c) * sin(t)
		a = a + j.spin
		r = r * (1 + WOBBLE * f * sin(3 * a + 1.3 * s.time + j.seed) + LAPPET * f ^ 8 * cos(LAPPETS * a))
		return r * cos(a), -HEIGHT * (1 + STRETCH * c) * cos(t), r * sin(a)
	end

	function stroke(j, strength)
		j.from = j.c
		j.peak = max(j.c, strength)
		j.stroke_at = s.time
		-- The water the bell pushes out rolls up into a ring.
		s.ring_count = s.ring_count + 1
		local ring = s.rings[s.ring_count % #s.rings + 1]
		local rim = j.size * RIM_Y
		ring.x, ring.y = j.x - j.sh * rim, j.y + j.ch * rim
		ring.dx, ring.dy = -j.sh, j.ch
		ring.ch, ring.sh = j.ch, j.sh
		ring.size, ring.at, ring.strength = j.size, s.time, strength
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
		local wave = s.time * 0.9 + r.phase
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

	local function move_jelly(j, target, active)
		local age = s.time - j.stroke_at
		j.c = squeeze(j, age)
		local thrust = active and age < CONTRACT and THRUST * j.peak or 0
		j.heading = j.heading + (max(-TILT, min(TILT, target)) - j.heading) * K_HEAD
		j.ch, j.sh = cos(j.heading), sin(j.heading)
		j.vx = (j.vx + j.sh * thrust * TICK) * (1 - DRAG * TICK)
		j.vy = (j.vy - j.ch * thrust * TICK + SINK * TICK) * (1 - DRAG * TICK)
		j.x, j.y = j.x + j.vx * j.size * TICK, j.y + j.vy * j.size * TICK
		j.spin = j.spin + SPIN * TICK

		local size, ch, sh = j.size, j.ch, j.sh
		for _, r in ipairs(j.tentacles) do
			local bx, by, bz = bell_point(j, 1, r.angle)
			move_rope(j, r, j.x + (bx * ch - by * sh) * size, j.y + (bx * sh + by * ch) * size, bz * size,
				SWAY + SWAY_LOUD * s.level[r.band])
		end
		local under = RIM_Y * 0.5
		for _, r in ipairs(j.arms) do
			local a = r.angle + j.spin
			local bx, bz = ARM_FROM * (1 - SQUEEZE * j.c) * cos(a), ARM_FROM * sin(a)
			move_rope(j, r, j.x + (bx * ch - under * sh) * size, j.y + (bx * sh + under * ch) * size, bz * size, SWAY)
		end
	end

	-- active is false during a pause: it doesn't stroke, it drifts.
	function swim(active)
		local jelly = s.jelly
		local t = s.time
		-- It leans a little now and then, and back towards the middle.
		local lean = 0.3 * sin(t * 0.13) + 0.15 * sin(t * 0.31 + 1) - 0.3 * jelly.x
		move_jelly(jelly, lean, active)
		-- The camera rises at the pace of the jelly and closes in on it, so
		-- a stroke shows as a lunge but the jelly stays in its place.
		local x, y = s.cam_x, s.cam_y
		s.pace = s.pace + (jelly.vy * jelly.size - s.pace) * K_PACE
		s.cam_x = x + (jelly.x - x) * K_CAM_X
		s.cam_y = y + (jelly.y - y) * K_CAM_Y + s.pace * TICK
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
	-- A real jelly strokes about once a second.
	local KICK_GAP = 0.9 -- s between two strokes on kicks
	local IDLE_GAP = 1.7 -- s between strokes when there is music but no kick
	local IDLE_STRENGTH = 0.55

	local SILENCE = 0.02
	local MUTE = 0.3 -- s without hits after a break, while the bands rise again

	local HIT_TYPICAL = 0.6 -- strength of a hit as strong as the recent ones

	local BAND_RELAX = 0.08 -- how fast the range of a band closes in, per second
	local BAND_SPAN = 0.12 -- its least width

	-- Smoothing factor per tick for a rate of r per second.
	local function per_tick(r)
		return 1 - exp(-r * TICK)
	end

	local K_LOUD = per_tick(1.5)
	local K_LEVEL_UP, K_LEVEL_DOWN = per_tick(12), per_tick(6)
	local K_THUMP = per_tick(8)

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

	-- Slow strokes to music without kicks.
	local function free_strokes()
		local since = s.time - s.jelly.stroke_at
		if s.quiet < SILENCE_STOP and since >= IDLE_GAP then
			stroke(s.jelly, IDLE_STRENGTH)
		end
	end

	-- Finds the kicks as rises of the low bands, not as levels, so a loud bass
	-- line doesn't hide them.
	local function detect_kicks(bands)
		local prev = s.prev
		if s.has_prev then
			local o = s.kick
			local rise = 0
			for i = o.from, o.to do
				rise = rise + max(0, bands[i] - prev[i])
			end
			local over = rise / max(o.mean + o.k * o.dev, o.floor)
			o.mean = o.mean * 0.92 + rise * 0.08
			o.dev = o.dev * 0.92 + abs(rise - o.mean) * 0.08
			local hit = over > 1 and o.since + 1 >= o.gap
			o.since = hit and 0 or o.since + 1
			if hit and s.mute <= 0 then
				-- Rate the hit against the recent ones, or every kick looks
				-- hard.
				local usual = s.typical
				local strength = HIT_TYPICAL
				if usual > 0 then
					strength = min(1, HIT_TYPICAL * over / usual)
					s.typical = usual + (over - usual) * 0.2
				else
					s.typical = over
				end
				-- A ring of light runs down the bell.
				s.kick_at, s.kick_strength = s.clock, strength
				s.thump = max(s.thump, strength)
				s.last_kick = s.clock
				if s.time - s.jelly.stroke_at >= KICK_GAP then
					stroke(s.jelly, 0.6 + 0.4 * strength)
				end
			end
		end
		s.has_prev = true
		for i = 1, BANDS do
			prev[i] = bands[i]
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
		s.loud = s.loud + (track_levels(bands) - s.loud) * K_LOUD
		s.clock, s.time = s.clock + TICK, s.time + TICK
		if not s.playing then
			-- The bands rise out of the break. That is no drum hit.
			s.has_prev, s.mute, s.playing = false, MUTE, true
		end
		s.mute = max(0, s.mute - TICK)
		s.thump = s.thump - s.thump * K_THUMP
		detect_kicks(bands)
		local sum = 0
		for i = 1, BANDS do
			sum = sum + bands[i]
		end
		s.quiet = sum / BANDS < SILENCE and s.quiet + TICK or 0
		free_strokes()
		swim(true)
	end

	-- The last tick of a frame gets the bands as cliamp gave them, the ticks
	-- before it get the bands on the way there.
	function play(bands, steps)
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

	-- The jelly stops swimming and drifts. Its light fades with the bands.
	function rest()
		s.playing = false
		s.time = s.time + TICK
		s.thump = s.thump - s.thump * K_THUMP
		local level = s.level
		for i = 1, BANDS do
			level[i] = level[i] - level[i] * K_LEVEL_DOWN
		end
		s.loud = s.loud - s.loud * K_LOUD
		swim(false)
	end
end

-- Drawing ----------------------------------------------------------------

local draw, resize

do
	-- The camera looks down on the jelly a little, so the rings of the bell
	-- are ellipses and its top shows.
	local PITCH = 0.32
	local CP, SP = cos(PITCH), sin(PITCH)

	-- Bell radii the panel is high: the whole jelly in a tall panel, only
	-- the bell and the start of its tentacles in a flat one.
	local TALL, FLAT = 4.1, 2
	local WIDE = 3.4 -- and wide, at least

	-- Grid of the bell: points around it and rings from apex to rim.
	local AROUND, LATITUDES, MERIDIANS = 48, 12, 16
	local MAX_SNOW = 400

	local EDGE_PUMP = 1.5 -- how much brighter the pulse of the beat makes the lines

	local KICK_RUN = 0.35 -- s the light of a kick takes from the apex to the rim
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

	-- Fixed places of the snow in the water.
	local snow_u, snow_v, snow_d, snow_big = {}, {}, {}, {}
	for i = 1, MAX_SNOW do
		snow_u[i], snow_v[i] = hash(i, 32), hash(i, 33)
		snow_d[i] = 0.25 + 0.7 * hash(i, 34) ^ 2
		snow_big[i] = hash(i, 35) < 0.04
	end

	-- Per cell: its dots, its color and the level of that color.
	local dots, inks, levels = {}, {}, {}
	-- Lookup from dot column x and dot row y to the cell and the dot in it.
	local cell_x, dot_x, cell_y, dot_y = {}, {}, {}, {}
	local out, chunks = {}, {}
	local CHUNK = 1000

	-- Per-frame state.
	local w, h, cols, rows -- panel size in dots and in cells
	local half_w, mid_y, unit -- where the middle of the bell goes, bell radius in dots
	local thump

	-- Scratch: the grid of the bell on the panel, and depth towards the
	-- camera per point, -1 at the back to 1 at the front.
	local gx, gy, gz = {}, {}, {}

	function resize(lines, columns)
		cols, rows, w, h = columns, lines, columns * 2, lines * 4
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

	-- Draws a chain as a line through its nodes, ox, oy the middle of its
	-- jelly on the panel, k dots per bell radius.
	local function draw_rope(j, r, ox, oy, k, ramp)
		local x, y, z = r.x, r.y, r.z
		local n = r.n
		local loud = s.level[r.band]
		local x0, y0
		for i = 1, n do
			local lx, ly, lz = x[i] - j.x, y[i] - j.y, z[i]
			local x1, y1 = ox + lx * k, oy + (ly * CP + lz * SP) * k
			if i > 1 then
				local along = (i - 1) / (n - 1)
				local front = (lz * CP - ly * SP) / j.size
				local level = 4 + floor(1.2 * front + 1.5 * loud + 0.5 - 2.5 * along)
				seg(x0, y0, x1, y1, ink(ramp, along, level), level)
			end
			x0, y0 = x1, y1
		end
	end

	-- An oral arm: a ribbon of three strands that ruffle around the chain.
	local function draw_arm(j, r, ox, oy, k, ramp)
		local x, y, z = r.x, r.y, r.z
		local n = r.n
		local time = s.time
		for strand = -1, 1 do
			local x0, y0
			for i = 1, n do
				local lx, ly, lz = x[i] - j.x, y[i] - j.y, z[i]
				local cx, cy = ox + lx * k, oy + (ly * CP + lz * SP) * k
				-- Across the chain, from the node before to the one after.
				local a, b = max(1, i - 1), min(n, i + 1)
				local tx, ty = x[b] - x[a], y[b] - y[a]
				local len = sqrt(tx * tx + ty * ty) + 1e-9
				local along = (i - 1) / (n - 1)
				local width = 0.09 * j.size * k * (1 - 0.5 * along)
					* (0.6 + 0.4 * sin(i * 1.9 + time * 2.1 + strand * 2 + r.phase))
				local x1, y1 = cx - ty / len * width * strand, cy + tx / len * width * strand
				if i > 1 then
					local front = (lz * CP - ly * SP) / j.size
					seg(x0, y0, x1, y1, ink(ramp, along, 4 + floor(front + 0.5) - (strand == 0 and 0 or 1)),
						4)
				end
				x0, y0 = x1, y1
			end
		end
	end

	-- Four horseshoes inside the bell, around its axis, the way a moon jelly
	-- has them.
	local function draw_core(j, ox, oy, k)
		local size, c, ch, sh = j.size, j.c, j.ch, j.sh
		local y = -HEIGHT * 0.35 * (1 + STRETCH * c)
		local reach = 0.4 * (1 - SQUEEZE * c)
		local level = 5 + floor(2 * s.level[1] + 0.5)
		for q = 0, 3 do
			local at = j.spin + (q + 0.5) * pi / 2
			local mx, mz = reach * cos(at), reach * sin(at)
			for loop = 0, 1 do
				local radius = (0.22 - 0.06 * loop) * (1 - 0.5 * SQUEEZE * c)
				local x0, y0
				for i = 0, 12 do
					-- The gap of the horseshoe faces the axis.
					local a = at + pi + 0.8 + i / 12 * (TAU - 1.6)
					local bx, bz = mx + radius * cos(a), mz + radius * sin(a)
					local wx, wy, wz = (bx * ch - y * sh) * size, (bx * sh + y * ch) * size, bz * size
					local x1, y1 = ox + wx * k, oy + (wy * CP + wz * SP) * k
					if i > 0 then
						seg(x0, y0, x1, y1, ink(CORE, i / 12, level - loop), level - loop)
					end
					x0, y0 = x1, y1
				end
			end
		end
	end

	local function draw_jelly(j)
		local k = unit
		local ox, oy = half_w + (j.x - s.cam_x) * k, mid_y + (j.y - s.cam_y) * k
		local size = j.size
		local reach = size * k * (TENTACLE_LEN * 1.25 + 1.5)
		if ox < -reach or ox > w + reach or oy < -reach or oy > h + reach then
			return
		end
		local ch, sh = j.ch, j.sh
		local around, latitudes = AROUND, LATITUDES

		-- The grid of the bell: latitude 0 is the apex, around wraps.
		for row = 0, latitudes do
			local f = row / latitudes
			for m = 1, around do
				local bx, by, bz = bell_point(j, f, (m - 1) / around * TAU)
				local wx, wy, wz = (bx * ch - by * sh) * size, (bx * sh + by * ch) * size, bz * size
				local at = row * around + m
				gx[at], gy[at], gz[at] = ox + wx * k, oy + (wy * CP + wz * SP) * k, (wz * CP - wy * SP) / size
			end
		end

		-- A kick runs a ring of light from the apex down to the rim.
		local wave = (s.clock - s.kick_at) / KICK_RUN
		wave = wave >= 0 and wave <= 1.1 and wave
		local pump = floor(EDGE_PUMP * thump + 0.5)

		-- Tentacles and arms behind the bell are drawn before it, but colors
		-- go by level anyway, so the order only matters for ties.
		for _, r in ipairs(j.tentacles) do
			if not r.fresh then
				draw_rope(j, r, ox, oy, k, TENTACLE)
			end
		end
		for _, r in ipairs(j.arms) do
			if not r.fresh then
				draw_arm(j, r, ox, oy, k, ARM)
			end
		end
		draw_core(j, ox, oy, k)

		-- Every third ring of the grid, and the rim. Their back half is
		-- faint, so the front reads as glass in front of it.
		for row = 2, latitudes do
			local rim = row == latitudes
			if rim or row % 3 == 0 then
				local f = row / latitudes
				local lit = wave and abs(f - wave) < 0.7 / latitudes
				local base = 3 + pump + (rim and 1 or 0)
				for m = 1, around do
					local a = row * around + m
					local b = row * around + m % around + 1
					local front = (gz[a] + gz[b]) / 2
					if front > 0 then
						local level = base + floor(1.5 * front + 0.5)
						if lit then
							level = LIT
						end
						seg(gx[a], gy[a], gx[b], gy[b], ink(BELL, f, level), level)
					elseif rim or front > -0.6 then
						local level = (rim and 2 or 1)
						seg(gx[a], gy[a], gx[b], gy[b], ink(BELL, f, level), level)
					end
				end
			end
		end
		-- Radial canals from the apex to the rim, on the front.
		local every = max(1, floor(around / MERIDIANS))
		for m = 1, around, every do
			for row = 0, latitudes - 1 do
				local a, b = row * around + m, (row + 1) * around + m
				local front = (gz[a] + gz[b]) / 2
				if front > -0.15 then
					local level = 2 + pump + floor(1.5 * front + 0.5)
					seg(gx[a], gy[a], gx[b], gy[b], ink(BELL, (row + 0.5) / latitudes, level), level)
				end
			end
		end
	end

	-- The rings of water the strokes leave behind: dotted ellipses that
	-- sink away from the bell and widen.
	local function draw_rings()
		for _, ring in ipairs(s.rings) do
			local back, radius, left = ring_state(s.time - ring.at)
			if back then
				local k = unit
				local size = ring.size
				local cx = half_w + (ring.x + ring.dx * back * size - s.cam_x) * k
				local cy = mid_y + (ring.y + ring.dy * back * size - s.cam_y) * k
				local level = floor(1 + 2.5 * left * ring.strength)
				local color = ink(BELL, 1, level)
				local n = 36
				local x0, y0
				for i = 0, n do
					local a = i / n * TAU
					local bx, bz = radius * cos(a) * size, radius * sin(a) * size
					local x1 = cx + bx * ring.ch * k
					local y1 = cy + (bx * ring.sh * CP + bz * SP) * k
					if i > 0 and i % 2 == 0 then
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
		local n = floor(min(MAX_SNOW, cols * rows / 10))
		local pad = 4
		local tw, th = w + 2 * pad, h + 2 * pad
		for i = 1, n do
			local d = snow_d[i]
			local k = unit * d
			local x = (snow_u[i] * tw - s.cam_x * k) % tw - pad
			local y = (snow_v[i] * th - s.cam_y * k + s.time * 0.06 * k) % th - pad
			local level = 1 + floor(d * 2.5)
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
	-- doesn't switch the color. The frame is joined in chunks because the Lua
	-- stack limits how many strings one concat takes.
	local function encode()
		local n, c, joined = 0, 0, 0
		for row = 1, rows do
			local color = 0
			for _ = 1, cols do
				c = c + 1
				local mask = dots[c]
				if mask ~= 0 and inks[c] ~= color then
					-- Two colors can share a sequence.
					if COLOR[inks[c]] ~= COLOR[color] then
						n = n + 1
						out[n] = COLOR[inks[c]]
					end
					color = inks[c]
				end
				n = n + 1
				out[n] = GLYPH[mask]
				if n >= CHUNK then
					joined = joined + 1
					chunks[joined] = table.concat(out, "", 1, n)
					n = 0
				end
			end
			if color ~= 0 then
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

	function draw()
		for i = 1, rows * cols do
			dots[i], inks[i], levels[i] = 0, 0, -huge
		end
		thump = s.thump
		draw_snow()
		draw_rings()
		draw_jelly(s.jelly)
		return encode()
	end
end

-- Plugin -----------------------------------------------------------------

local FRAME = 0.05 -- assumed time between two frames when the clock is no help
local MAX_GAP = 0.25 -- a longer wait than this is a break, not a slow frame
local MAX_STEPS = 4
local DRAW_GAP = 0.04 -- s between two draws

local last_at, last_frame, backlog = nil, nil, 0
local text, text_rows, text_cols -- the last frame drawn, and its size
local dirty, drawn_at = true, 0

function p:init()
	reset()
	text_rows, text_cols = nil, nil
	last_at, last_frame, backlog, dirty = nil, nil, 0, true
end

function p:render(bands, frame, rows, cols)
	rows, cols = floor(rows), floor(cols)
	if rows < 1 or cols < 1 then
		return ""
	end

	local now = os.clock() -- wall time in cliamp's Lua VM
	local state = cliamp.player.state()
	if state == "stopped" then
		s.playing, last_at = false, nil
	elseif state == "paused" or frame ~= last_frame then
		-- cliamp also renders between its ticks, on a key press for
		-- example. The bands are only new when the frame number is. A pause
		-- holds the frame number.
		local dt = last_at and now - last_at or FRAME
		if dt <= 0 or dt > MAX_GAP then
			dt = FRAME
			s.playing = false
		end
		last_at, last_frame = now, frame
		backlog = backlog + dt
		local steps = min(MAX_STEPS, floor((backlog + 1e-6) / TICK))
		backlog = backlog - steps * TICK
		if backlog > TICK then
			backlog = 0
		end
		if state == "paused" then
			for _ = 1, steps do
				rest()
			end
		elseif steps > 0 then
			play(bands, steps)
		end
		dirty = dirty or steps > 0
	end

	if rows ~= text_rows or cols ~= text_cols then
		resize(rows, cols)
		text, text_rows, text_cols = nil, rows, cols
	end
	-- cliamp shows 20 frames a second, so drawing more often is wasted.
	if not text or dirty and now - drawn_at > DRAW_GAP then
		text = draw()
		dirty, drawn_at = false, now
	end
	return text
end
