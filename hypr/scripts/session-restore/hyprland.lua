-- session-restore: opens the apps save.py remembered, once, arranged as before.
-- Loaded by hyprland.lua (after launch-splash):
--
--   dofile(".../session-restore/hyprland.lua")()   -- in "hyprland.start"
--
-- Apps start through app-open.sh, so launch-splash shows a placeholder for the
-- slow ones and puts the app in its place later. New windows wait on a hidden
-- workspace until all of their workspace are there, then it is built in one go,
-- without ever switching to it.

local FILE = os.getenv("SESSION_FILE") or (os.getenv("HOME") .. "/.local/state/hypr-session.lua")
local OPEN = os.getenv("HOME") .. "/.config/dotfiles/hypr/scripts/app-open.sh"
local NOTES = (os.getenv("XDG_RUNTIME_DIR") or "/tmp") .. "/launch-splash/"
local HIDDEN = "special:session-restore"
local PATIENCE = 700 -- ms after its first window, then a workspace is built with what is there
local AGAIN = 4000   -- ms, for apps that open all their windows themselves
local LATE = 60000   -- ms, until then a slow app still gets its place

return function()
    local f = io.open(FILE, "r")
    if not f then return end
    f:close()
    local ok, state = pcall(dofile, FILE)
    os.remove(FILE) -- first of all: whatever goes wrong, it does so only once
    if not ok or type(state) ~= "table" then return end

    local slots, shown, waiting = state.slots, {}, {}

    local function window(slot) return slot.address and hl.get_window("address:" .. slot.address) end
    local function sel(slot) return "address:" .. slot.address end
    local function move(slot, to)
        hl.dispatch(hl.dsp.window.move({ workspace = to, window = sel(slot), follow = false }))
    end
    local function xy(v) return v.x or v[1], v.y or v[2] end

    -- The tree without windows that are not there (or were taken elsewhere).
    local function prune(node)
        if type(node) == "number" then
            local w = window(slots[node])
            local ws = w and w.workspace
            return ws and (ws.id == slots[node].ws or ws.name == HIDDEN) and node or nil
        end
        local a, b = prune(node.first), prune(node.second)
        if a and b then return { axis = node.axis, share = node.share, first = a, second = b } end
        return a or b
    end
    local function leaves(node, out)
        if type(node) == "number" then
            out[#out + 1] = slots[node]
        else
            leaves(node.first, out)
            leaves(node.second, out)
        end
        return out
    end

    -- The first leaf of `node` already fills its whole box. On a workspace that
    -- is not showing, dwindle splits the tile below the cursor.
    local function split(node, ws)
        if type(node) == "number" then return end
        local old, new = leaves(node, {})[1], leaves(node.second, {})[1]
        local x, y = xy(window(old).at)
        local w, h = xy(window(old).size)
        hl.dispatch(hl.dsp.cursor.move({ x = math.floor(x + w / 2), y = math.floor(y + h / 2) }))
        move(new, ws)
        local nw, nh = xy(window(old).size)
        if node.axis == "x" then nw = math.floor(w * node.share + 0.5) else nh = math.floor(h * node.share + 0.5) end
        hl.dispatch(hl.dsp.window.resize({ x = nw, y = nh, window = sel(old) }))
        split(node.first, ws)
        split(node.second, ws)
    end

    local function floating(slot)
        local w = window(slot)
        if not w then return end
        local mon = w.monitor or hl.get_active_monitor()
        local mx, my = mon.x or 0, mon.y or 0
        if not w.floating then hl.dispatch(hl.dsp.window.float({ action = "enable", window = sel(slot) })) end
        hl.dispatch(hl.dsp.window.resize({ x = slot.float.w, y = slot.float.h, window = sel(slot) }))
        hl.dispatch(hl.dsp.window.move({ x = mx + slot.float.x, y = my + slot.float.y, window = sel(slot) }))
    end

    local function build(ws)
        local first = not shown[ws]
        shown[ws] = true
        local pos = hl.get_cursor_pos()
        local force = hl.get_config("dwindle.force_split")
        hl.config({ cursor = { no_warps = true }, dwindle = { force_split = 2, use_active_for_splits = false } })
        local done, err = pcall(function()
            for _, t in ipairs(state.trees) do
                local tree = t.ws == ws and prune(t.tree)
                if tree then
                    local tiles = leaves(tree, {})
                    for _, s in ipairs(tiles) do
                        if window(s).floating then hl.dispatch(hl.dsp.window.float({ action = "disable", window = sel(s) })) end
                        if window(s).workspace.name ~= HIDDEN then move(s, HIDDEN) end
                    end
                    move(tiles[1], ws)
                    split(tree, ws)
                end
            end
            for _, s in ipairs(slots) do
                if s.ws == ws and window(s) then
                    if s.float and window(s).workspace.name == HIDDEN then
                        move(s, ws)
                        floating(s)
                    end
                    if s.full ~= 0 and (window(s).fullscreen or 0) == 0 then
                        hl.dispatch(hl.dsp.window.fullscreen({ window = sel(s), mode = s.full == 1 and "maximized" or "fullscreen" }))
                    end
                end
            end
        end)
        if pos then hl.dispatch(hl.dsp.cursor.move({ x = math.floor(pos.x), y = math.floor(pos.y) })) end
        local here = hl.get_active_workspace()
        if first and here and here.id == ws then
            for _, s in ipairs(slots) do
                if s.focused and window(s) then hl.dispatch(hl.dsp.focus({ window = sel(s) })) end
            end
        end
        hl.config({ cursor = { no_warps = false }, dwindle = { force_split = force or 0, use_active_for_splits = true } })
        if not done then print("session-restore: " .. tostring(err)) end
    end

    local function arrived(slot)
        move(slot, HIDDEN)
        local ws, missing = slot.ws, false
        for _, s in ipairs(slots) do missing = missing or (s.ws == ws and not s.address) end
        -- Never from inside the event: the window is still being set up.
        if not missing or shown[ws] then
            hl.timer(function() build(ws) end, { timeout = 30, type = "oneshot" })
        elseif not waiting[ws] then
            waiting[ws] = true
            hl.timer(function() if not shown[ws] then build(ws) end end, { timeout = PATIENCE, type = "oneshot" })
        end
    end

    local function start(slot, plain)
        hl.exec_cmd(slot.id ~= "" and not plain and (OPEN .. " " .. slot.id .. " " .. slot.cmd) or slot.cmd)
    end

    -- The app is there. If it had more windows and does not open them by itself,
    -- start it once more for each of them.
    local asked = {}
    local function open_rest(pid)
        if asked[pid] then return end
        asked[pid] = true
        hl.timer(function()
            for _, s in ipairs(slots) do
                if s.pid == pid and not s.address then
                    start(s)
                    asked[pid] = nil -- the next one after this one
                    return
                end
            end
        end, { timeout = AGAIN, type = "oneshot" })
    end

    -- The classes of the app a placeholder stands for.
    local function placeholder_classes(pid)
        local note, classes = io.open(NOTES .. math.floor(pid)), {}
        if note then
            for class in (note:read("l") or ""):gmatch("[^\t]+") do classes[class:lower()] = true end
            note:close()
        end
        return classes
    end

    local sub = hl.on("window.open", function(w)
        if not w then return end
        if w.class == "launch-splash" then
            local classes = placeholder_classes(w.pid)
            for _, s in ipairs(slots) do
                if not s.address and classes[s.class:lower()] then
                    s.address, s.placeholder = w.address, true
                    arrived(s)
                    return
                end
            end
            return
        end
        local class = (w.initial_class or w.class or ""):lower()
        local free
        for _, s in ipairs(slots) do
            if s.class:lower() == class and (s.float or not w.floating) then
                if s.placeholder then -- launch-splash has just put it there
                    s.address, s.placeholder = w.address, nil
                    if s.float and shown[s.ws] then hl.timer(function() floating(s) end, { timeout = 30, type = "oneshot" }) end
                    open_rest(s.pid)
                    return
                end
                free = free or (not s.address and s) or nil
            end
        end
        if free then
            free.address = w.address
            arrived(free)
            open_rest(free.pid)
        end
    end)
    hl.timer(function() sub:remove() end, { timeout = LATE, type = "oneshot" })

    hl.dispatch(hl.dsp.focus({ workspace = state.active }))
    local started = {}
    for _, s in ipairs(slots) do -- several windows of one process: once
        if not started[s.pid] then
            -- launch-splash ignores a second start of the same command
            start(s, started[s.cmd])
            started[s.pid], started[s.cmd] = true, true
        end
    end
end
