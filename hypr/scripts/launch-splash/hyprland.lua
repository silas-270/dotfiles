-- launch-splash: puts an app's window exactly where its placeholder is, on
-- whatever workspace that is, and without taking the focus from a window that
-- was picked in the meantime. Loaded by hyprland.lua:
--
--   dofile(".../launch-splash/hyprland.lua")(function() <window animations> end)
--
-- The placeholder follows along through custom events on Hyprland's socket and
-- then dissolves into the app by itself (src/veil.rs).

return function(normal_animations)
    local CLASS = "launch-splash"
    local dir = (os.getenv("XDG_RUNTIME_DIR") or "/tmp") .. "/launch-splash/"
    local placeholders, veils = {}, 0
    local coming = {} -- app window -> what it was like before it opened

    hl.curve("dissolve", { type = "bezier", points = { {0.4, 0.0}, {0.6, 1.0} } })

    local function tell(what, p, w)
        hl.dispatch(hl.dsp.event(("launch-splash %s %d %s"):format(what, p.pid, w.address)))
    end

    -- What the placeholder knows about its app: window classes, loader or not.
    local function notes(pid)
        local n = { classes = {}, loader = false }
        local f = io.open(dir .. math.floor(pid))
        if not f then return n end
        for class in (f:read("l") or ""):gmatch("[^\t]+") do n.classes[class] = true end
        n.loader = f:read("l") == "loader"
        f:close()
        return n
    end

    -- The placeholder a new window belongs to: the one that started its process,
    -- or else the one waiting for its class (when a running app opens it).
    local function placeholder_of(w)
        local pid = w.pid
        for _ = 1, 32 do
            for _, p in pairs(placeholders) do
                if p.pid == pid then return p end
            end
            local f = pid and pid > 1 and io.open("/proc/" .. math.floor(pid) .. "/stat")
            if not f then break end
            local stat = f:read("a")
            f:close()
            pid = tonumber(stat:match(".*%) %S (%d+)"))
        end
        for _, p in pairs(placeholders) do
            if p.notes.classes[(w.class or ""):lower()] then return p end
        end
    end

    local function is_fullscreen(w) return w ~= nil and (w.fullscreen or 0) ~= 0 end

    local function place(p, w, focused, fullscreen)
        local ph = hl.get_window("address:" .. p.address)
        if not ph or not ph.workspace then return end
        local app, old = "address:" .. w.address, "address:" .. p.address
        local here = w.workspace and w.workspace.id == ph.workspace.id
        hl.config({ cursor = { no_warps = true } })
        if is_fullscreen(ph) then hl.dispatch(hl.dsp.window.fullscreen({ window = old })) end
        if not here then
            hl.dispatch(hl.dsp.window.move({ workspace = ph.workspace.id, window = app, follow = false }))
        end
        if not ph.floating and not w.floating then
            hl.dispatch(hl.dsp.window.swap({ target = old, window = app }))
        end
        hl.dispatch(hl.dsp.window.move({ workspace = "special:launch-splash", window = old, follow = false }))
        if here and focused and focused ~= p.address and hl.get_window("address:" .. focused) then
            hl.dispatch(hl.dsp.focus({ window = "address:" .. focused }))
        end
        if fullscreen then hl.dispatch(hl.dsp.window.fullscreen({ window = app })) end
        hl.config({ cursor = { no_warps = false } })
    end

    hl.on("window.open_early", function(w)
        if not w or w.class == CLASS then return end
        local p = placeholder_of(w)
        if not p then return end
        tell("coming", p, w)
        local active = hl.get_active_window()
        coming[w.address] = { p = p, focused = active and active.address,
            -- a new window ends it, so look now
            fullscreen = is_fullscreen(hl.get_window("address:" .. p.address)) }
        -- It takes over a place instead of arriving, so nothing slides.
        hl.animation({ leaf = "windowsIn", enabled = false })
        hl.animation({ leaf = "windowsMove", enabled = false })
        hl.animation({ leaf = "fadeIn", enabled = veils == 0, speed = 2.5, bezier = "dissolve" })
        hl.timer(normal_animations, { timeout = 300, type = "oneshot" })
    end)

    hl.on("window.open", function(w)
        if not w then return end
        if w.class == CLASS then
            placeholders[w.address] = { address = w.address, pid = w.pid, notes = notes(w.pid) }
            return
        end
        local c = coming[w.address]
        coming[w.address] = nil
        if not c or not placeholders[c.p.address] then return end
        local ph = hl.get_window("address:" .. c.p.address)
        if w.floating and c.p.notes.loader and ph and not ph.floating then
            tell("loader", c.p, w) -- the real window is still to come
            return
        end
        placeholders[c.p.address] = nil
        place(c.p, w, c.focused, c.fullscreen)
        tell("placed", c.p, w)
    end)

    hl.on("window.destroy", function(w)
        if w then placeholders[w.address], coming[w.address] = nil, nil end
    end)
    hl.on("layer.opened", function(l)
        if l and l.namespace == CLASS then veils = veils + 1 end
    end)
    hl.on("layer.closed", function(l)
        if l and l.namespace == CLASS then veils = math.max(0, veils - 1) end
    end)
end
