-- Jellyfish: a jellyfish drawn with Braille dots.

local p = plugin.register({
	name = "Jellyfish",
	type = "visualizer",
	version = "0.1.0",
	description = "A jellyfish that swims to the beat",
})

local abs, floor, max, min = math.abs, math.floor, math.max, math.min
local sin, cos = math.sin, math.cos
local pi, huge = math.pi, math.huge
local TAU = 2 * pi

-- Simulation step in seconds. Independent of how often cliamp calls render.
local TICK = 0.025

-- Colors -----------------------------------------------------------------

local RESET = "\27[0m"

-- A color is a ramp, a step along it and a level of light. A ramp runs
-- between two colors: that of the bell from its top to its rim. Levels 1 to 6
-- go from faint to full, LIT is lightened towards white. A cell keeps the
-- color of the brightest dot drawn into it.
local BELL = 1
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
	}

	-- Ends of each ramp.
	local ENDS = {
		[BELL] = { "top", "rim" },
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

-- State -----------------------------------------------------------------

local s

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

-- x and y are in bell radii, size scales the whole jelly.
local function new_jelly(seed, size)
	return {
		seed = seed,
		size = size,
		x = 0,
		y = 0,
		spin = hash(seed, 1) * TAU,
		stroke_at = -huge,
		peak = 0, -- squeeze at the end of the contraction
		from = 0, -- and at its start
		c = 0, -- squeeze now, about 0..1
	}
end

local function reset()
	s = { time = 0 } -- s
	s.jelly = new_jelly(1, 1)
end

reset()

-- Swimming -------------------------------------------------------------

-- stroke squeezes the bell, swim moves it by a tick.
local stroke, swim, bell_point

do
	local CONTRACT, RELAX = 0.3, 0.8 -- s of a stroke
	local OVERSHOOT = 0.12 -- how far the bell flares out while it relaxes
	local SPIN = 0.1 -- rad/s around its axis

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

	-- A point on the surface of the bell at latitude f and angle a, in bell
	-- radii.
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
	end

	function swim()
		local j = s.jelly
		j.c = squeeze(j, s.time - j.stroke_at)
		j.spin = j.spin + SPIN * TICK
	end
end

-- One tick of the simulation. A real jelly strokes about once a second.
local STROKE_EVERY = 1.2

local function step()
	s.time = s.time + TICK
	if s.time - s.jelly.stroke_at >= STROKE_EVERY then
		stroke(s.jelly, 0.8)
	end
	swim()
end

-- Drawing ----------------------------------------------------------------

local draw, resize

do
	-- The camera looks down on the jelly a little, so the rings of the bell
	-- are ellipses and its top shows.
	local PITCH = 0.32
	local CP, SP = cos(PITCH), sin(PITCH)

	-- Bell radii the panel shows, at least.
	local WIDE, HIGH = 3.4, 2

	-- Grid of the bell: points around it and rings from apex to rim.
	local AROUND, LATITUDES, MERIDIANS = 48, 12, 16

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

	-- Per cell: its dots, its color and the level of that color.
	local dots, inks, levels = {}, {}, {}
	-- Lookup from dot column x and dot row y to the cell and the dot in it.
	local cell_x, dot_x, cell_y, dot_y = {}, {}, {}, {}
	local out, chunks = {}, {}
	local CHUNK = 1000

	-- Per-frame state.
	local w, h, cols, rows -- panel size in dots and in cells
	local half_w, mid_y, unit -- where the middle of the bell goes, bell radius in dots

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
		unit = max(1, min(w / WIDE, h / HIGH))
		half_w = w / 2
		mid_y = unit * (0.3 + HEIGHT)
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

	-- The color of ramp at share f of the way along it, at level.
	local function ink(ramp, f, level)
		return (ramp - 1) * RAMP + floor(max(0, min(1, f)) * (STEPS - 1) + 0.5) * LIT + max(1, min(LIT, level))
	end

	local function draw_jelly(j)
		local k = unit
		local ox, oy = half_w + j.x * k, mid_y + j.y * k
		local size = j.size
		local around, latitudes = AROUND, LATITUDES

		-- The grid of the bell: latitude 0 is the apex, around wraps.
		for row = 0, latitudes do
			local f = row / latitudes
			for m = 1, around do
				local bx, by, bz = bell_point(j, f, (m - 1) / around * TAU)
				local wx, wy, wz = bx * size, by * size, bz * size
				local at = row * around + m
				gx[at], gy[at], gz[at] = ox + wx * k, oy + (wy * CP + wz * SP) * k, (wz * CP - wy * SP) / size
			end
		end

		-- Every third ring of the grid, and the rim. Their back half is
		-- faint, so the front reads as glass in front of it.
		for row = 2, latitudes do
			local rim = row == latitudes
			if rim or row % 3 == 0 then
				local f = row / latitudes
				local base = 3 + (rim and 1 or 0)
				for m = 1, around do
					local a = row * around + m
					local b = row * around + m % around + 1
					local front = (gz[a] + gz[b]) / 2
					if front > 0 then
						local level = base + floor(1.5 * front + 0.5)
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
					local level = 2 + floor(1.5 * front + 0.5)
					seg(gx[a], gy[a], gx[b], gy[b], ink(BELL, (row + 0.5) / latitudes, level), level)
				end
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

function p:render(_, frame, rows, cols)
	rows, cols = floor(rows), floor(cols)
	if rows < 1 or cols < 1 then
		return ""
	end

	local now = os.clock() -- wall time in cliamp's Lua VM
	if frame ~= last_frame then
		-- cliamp also renders between its ticks, on a key press for
		-- example. Only a new frame number is a new frame.
		local dt = last_at and now - last_at or FRAME
		if dt <= 0 or dt > MAX_GAP then
			dt = FRAME
		end
		last_at, last_frame = now, frame
		backlog = backlog + dt
		local steps = min(MAX_STEPS, floor((backlog + 1e-6) / TICK))
		backlog = backlog - steps * TICK
		if backlog > TICK then
			backlog = 0
		end
		for _ = 1, steps do
			step()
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
