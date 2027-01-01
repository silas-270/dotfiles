-- tile-fullscreen: fullscreen for a whole workspace. All tiles stay visible, but
-- the bar, borders and gaps are gone. Remembered per workspace. Loaded by hyprland.lua:
--
--   local toggle = dofile(".../tile-fullscreen.lua")
--
-- The bar listens for "rustbar hide" / "rustbar show" on Hyprland's event socket.

local rules = {} -- workspace id -> its rule, enabled while the workspace is fullscreen

-- There is one bar, so only the workspace on its monitor matters.
local function sync_bar()
    for _, layer in ipairs(hl.get_layers()) do
        if layer.namespace == "rustbar" and layer.monitor then
            local ws = layer.monitor.active_workspace
            local rule = ws and rules[ws.id]
            local hide = rule ~= nil and rule:is_enabled()
            hl.dispatch(hl.dsp.event(hide and "rustbar hide" or "rustbar show"))
            return
        end
    end
end

for _, event in ipairs({ "workspace.active", "workspace.move_to_monitor", "monitor.removed", "config.reloaded" }) do
    hl.on(event, sync_bar)
end
hl.on("layer.opened", function(layer)
    if layer and layer.namespace == "rustbar" then
        -- a bar that just started may not be listening yet
        hl.timer(sync_bar, { timeout = 500, type = "oneshot" })
    end
end)

return function()
    local ws = hl.get_active_workspace()
    if not ws then return end
    local rule = rules[ws.id]
    if rule then
        rule:set_enabled(not rule:is_enabled())
    else
        rules[ws.id] = hl.workspace_rule({
            workspace = tostring(math.floor(ws.id)),
            gaps_in = 0, gaps_out = 0, no_border = true, no_rounding = true,
        })
    end
    sync_bar()
end
