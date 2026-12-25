if not CLIENT then return end

-- Silicon Custom Loading Overlay (triggers when server has tag "silicon" in sv_tags)
-- Renders on top of ALL GMod UI via SiliconUI DX9 Present hook on a background Rust thread
-- so the loading screen stays smooth without freezes, and holds +3s after map load completes.

SiliconUI = SiliconUI or {}
SiliconUI.LOADING_TAG = "silicon"
SiliconUI.LOADING_HOLD_SECONDS = 6.0

local function ServerHasSiliconTag()
    local tags = string.lower(GetConVar("sv_tags") and GetConVar("sv_tags"):GetString() or "")
    if string.find(tags, SiliconUI.LOADING_TAG, 1, true) then return true end
    if Silicon and Silicon.Config then return true end
    return false
end

local function LoadLoadingAssets()
    SiliconUI.LoadFont("Manrope", "resource/fonts/manrope-500.ttf")
    SiliconUI.LoadFont("Manrope", "resource/fonts/manrope-600.ttf")
    SiliconUI.LoadFont("Manrope", "resource/fonts/manrope-700.ttf")
    SiliconUI.LoadFont("Manrope", "resource/fonts/manrope-800.ttf")
    SiliconUI.LoadFont("Geist Mono", "resource/fonts/geist-mono-400.ttf")
    SiliconUI.LoadFont("Geist Mono", "resource/fonts/geist-mono-500.ttf")
    SiliconUI.LoadFont("Geist Mono", "resource/fonts/geist-mono-600.ttf")

    SiliconUI.LoadAsset("asset://logo_silicon", "materials/silicon/logo_silicon.png")
    local hasBg = SiliconUI.LoadAsset("asset://loading_bg", "materials/silicon/loading_bg.jpg")
        or SiliconUI.LoadAsset("asset://loading_bg", "materials/silicon/loading_bg.png")
    return hasBg
end

function SiliconUI.ShowLoadingHold(extraSeconds)
    if not SiliconUI.IsAvailable() then return end
    if not ServerHasSiliconTag() then return end

    local hold = tonumber(extraSeconds) or SiliconUI.LOADING_HOLD_SECONDS
    local hasBg = LoadLoadingAssets()
    local serverName = GetHostName()
    if not serverName or serverName == "" then serverName = "Silicon RP" end
    local gm = engine.ActiveGamemode() or "sandbox"

    SiliconUI.RegisterScreen("silicon_loading", "silicon_ui/screens/loading.html", {
        z = 9999,
        interactive = true,
        visible = true,
    })

    local start = SysTime()
    SiliconUI.SetState("silicon_loading", {
        hasBg = hasBg,
        serverName = serverName,
        mapName = game.GetMap(),
        gamemode = gm,
        status = "Загрузка завершена",
        detail = "Подготовка сцены — 100%",
        progressPct = 100,
    })

    SiliconUI.OnEvent("silicon_loading", function(ev)
        if ev == "cancel" then
            RunConsoleCommand("disconnect")
            SiliconUI.SetVisible("silicon_loading", false)
        end
    end)

    local shownTime = 0
    local startedAt = SysTime()
    local warmFrames = 0
    hook.Add("Think", "SiliconUI_LoadingHold", function()
        local dt = FrameTime()
        if dt > 0 and dt < 0.08 then
            warmFrames = warmFrames + 1
            if warmFrames > 2 then
                shownTime = shownTime + dt
            end
        end
        if shownTime >= hold or (SysTime() - startedAt) >= 24.0 then
            hook.Remove("Think", "SiliconUI_LoadingHold")
            SiliconUI.SetVisible("silicon_loading", false)
            return
        end
    end)
end

LoadLoadingAssets()

hook.Add("InitPostEntity", "SiliconUI_AutoLoadingHold", function()
    if ServerHasSiliconTag() then
        SiliconUI.ShowLoadingHold(SiliconUI.LOADING_HOLD_SECONDS)
    end
end)
