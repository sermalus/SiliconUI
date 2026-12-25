if not CLIENT then return end

SiliconUI = SiliconUI or {}
local overrides = {}

--- Replace standard Garry's Mod system UI with a SiliconUI screen.
-- Supported targets: "HUD", "Scoreboard", "SpawnMenu", "ContextMenu", "Chat"
function SiliconUI.ReplaceSystemUI(target, screenId)
    overrides[target] = screenId
end

function SiliconUI.ClearSystemUI(target)
    overrides[target] = nil
end

local HIDE_HUD = {
    CHudHealth = true,
    CHudBattery = true,
    CHudAmmo = true,
    CHudSecondaryAmmo = true,
    CHudCrosshair = true,
}

hook.Add("HUDShouldDraw", "SiliconUI_SystemHUD", function(name)
    if overrides["HUD"] and HIDE_HUD[name] and SiliconUI.IsAvailable() then
        return false
    end
end)

hook.Add("ScoreboardShow", "SiliconUI_ScoreboardShow", function()
    local id = overrides["Scoreboard"]
    if id and SiliconUI.IsAvailable() then
        SiliconUI.SetVisible(id, true)
        SiliconUI.SetFocus(true)
        return false
    end
end)

hook.Add("ScoreboardHide", "SiliconUI_ScoreboardHide", function()
    local id = overrides["Scoreboard"]
    if id and SiliconUI.IsAvailable() then
        SiliconUI.SetVisible(id, false)
        SiliconUI.SetFocus(false)
        return false
    end
end)

hook.Add("OnSpawnMenuOpen", "SiliconUI_SpawnMenuOpen", function()
    local id = overrides["SpawnMenu"]
    if id and SiliconUI.IsAvailable() then
        SiliconUI.SetVisible(id, true)
        SiliconUI.SetFocus(true)
        return false
    end
end)

hook.Add("OnSpawnMenuClose", "SiliconUI_SpawnMenuClose", function()
    local id = overrides["SpawnMenu"]
    if id and SiliconUI.IsAvailable() then
        SiliconUI.SetVisible(id, false)
        SiliconUI.SetFocus(false)
        return false
    end
end)

hook.Add("OnContextMenuOpen", "SiliconUI_ContextMenuOpen", function()
    local id = overrides["ContextMenu"]
    if id and SiliconUI.IsAvailable() then
        SiliconUI.SetVisible(id, true)
        SiliconUI.SetFocus(true)
        return false
    end
end)

hook.Add("OnContextMenuClose", "SiliconUI_ContextMenuClose", function()
    local id = overrides["ContextMenu"]
    if id and SiliconUI.IsAvailable() then
        SiliconUI.SetVisible(id, false)
        SiliconUI.SetFocus(false)
        return false
    end
end)

hook.Add("StartChat", "SiliconUI_StartChat", function()
    local id = overrides["Chat"]
    if id and SiliconUI.IsAvailable() then
        SiliconUI.SetVisible(id, true)
        SiliconUI.SetFocus(true)
        return true
    end
end)
