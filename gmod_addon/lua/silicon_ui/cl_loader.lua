if not CLIENT then return end

SiliconUI = SiliconUI or {}
SiliconUI.MIN_VERSION = "0.1.0"
SiliconUI.INSTALL_CMD_WIN = "irm https://raw.githubusercontent.com/sermalus/SiliconUI/main/installers/install.ps1 | iex"
SiliconUI.INSTALL_CMD_LINUX = "curl -fsSL https://raw.githubusercontent.com/sermalus/SiliconUI/main/installers/install.sh | sh"

local cvEnabled = CreateClientConVar("siliconui_enabled", "1", true, false, "Enable native SiliconUI Rust engine (0 = fallback to legacy UI)")
local loaded = false
local loadedFonts = {}
local loadedAssets = {}
local eventListeners = {}
local screens = {}

local function TryLoadModule()
    if loaded then return true end
    if not cvEnabled:GetBool() then return false end
    local ok, err = pcall(require, "siliconui")
    if not ok or not siliconui or not siliconui.Version then
        SiliconUI.LoadError = tostring(err)
        return false
    end
    loaded = true
    SiliconUI.Version = siliconui.Version()
    SiliconUI.Backend = siliconui.Backend()
    print(string.format("[SiliconUI] Loaded v%s (%s, hooked=%s)", SiliconUI.Version, SiliconUI.Backend, tostring(siliconui.Hooked)))
    return true
end

function SiliconUI.IsAvailable()
    if not cvEnabled:GetBool() then return false end
    return TryLoadModule()
end

function SiliconUI.LoadFont(family, path)
    if not SiliconUI.IsAvailable() then return false end
    local key = family .. ":" .. path
    if loadedFonts[key] then return true end
    local raw = file.Read(path, "GAME")
    if not raw or #raw == 0 then return false end
    local ok = siliconui.LoadFont(family, raw)
    if ok then loadedFonts[key] = true end
    return ok
end

function SiliconUI.LoadAsset(uri, path)
    if not SiliconUI.IsAvailable() then return false end
    if loadedAssets[uri] then return true end
    local raw = file.Read(path, "GAME")
    if not raw or #raw == 0 then return false end
    local ok = siliconui.LoadAsset(uri, raw)
    if ok then loadedAssets[uri] = true end
    return ok
end

function SiliconUI.RegisterScreen(id, path, opts)
    opts = opts or {}
    screens[id] = {
        id = id,
        path = path,
        z = opts.z or 10,
        interactive = opts.interactive == true,
        fonts = opts.fonts or {},
        assets = opts.assets or {},
        visible = opts.visible ~= false,
        mounted = false,
    }
    if not SiliconUI.IsAvailable() then return false end
    return SiliconUI.MountScreen(id)
end

function SiliconUI.MountScreen(id)
    local sc = screens[id]
    if not sc or not SiliconUI.IsAvailable() then return false end
    for fam, fpath in pairs(sc.fonts) do
        SiliconUI.LoadFont(fam, fpath)
    end
    for uri, apath in pairs(sc.assets) do
        SiliconUI.LoadAsset(uri, apath)
    end
    local html = file.Read(sc.path, "GAME")
    if not html or #html == 0 then
        print("[SiliconUI] Missing screen HTML:", sc.path)
        return false
    end
    siliconui.Mount(id, html, { z = sc.z, interactive = sc.interactive })
    siliconui.SetVisible(id, sc.visible)
    sc.mounted = true
    return true
end

function SiliconUI.SetState(id, tbl)
    if not SiliconUI.IsAvailable() then return end
    local json = isstring(tbl) and tbl or (util.TableToJSON(tbl or {}) or "{}")
    siliconui.SetState(id, json)
end

function SiliconUI.SetVisible(id, on)
    if screens[id] then screens[id].visible = on == true end
    if not SiliconUI.IsAvailable() then return end
    siliconui.SetVisible(id, on == true)
end

function SiliconUI.SetFocus(on)
    if not SiliconUI.IsAvailable() then return end
    local active = on == true
    siliconui.SetFocus(active)
    gui.EnableScreenClicker(active)
end

function SiliconUI.OnEvent(id, fn)
    eventListeners[id] = eventListeners[id] or {}
    table.insert(eventListeners[id], fn)
end

function SiliconUI.GetScreens()
    return screens
end

function SiliconUI.ShowInstallPrompt()
    if IsValid(SiliconUI._prompt) then return end
    local cmd = system.IsLinux() and SiliconUI.INSTALL_CMD_LINUX or SiliconUI.INSTALL_CMD_WIN
    local f = vgui.Create("DFrame")
    f:SetSize(520, 210)
    f:Center()
    f:SetTitle("SiliconUI — требуется разовая установка модуля")
    f:MakePopup()
    local lbl = vgui.Create("DLabel", f)
    lbl:Dock(TOP)
    lbl:DockMargin(12, 8, 12, 8)
    lbl:SetWrap(true)
    lbl:SetAutoStretchVertical(true)
    lbl:SetText("Движок интерфейса ставится 1 раз (~11 МБ). Пока он не установлен, сервер автоматически использует резервный интерфейс.\n\nВыполни команду в " .. (system.IsLinux() and "Terminal:" or "PowerShell:"))
    local entry = vgui.Create("DTextEntry", f)
    entry:Dock(TOP)
    entry:DockMargin(12, 0, 12, 10)
    entry:SetValue(cmd)
    entry:SetEditable(false)
    local btn = vgui.Create("DButton", f)
    btn:Dock(TOP)
    btn:DockMargin(12, 0, 12, 12)
    btn:SetTall(32)
    btn:SetText("Скопировать команду установки")
    btn.DoClick = function()
        SetClipboardText(cmd)
        btn:SetText("Скопировано! Вставь команду и перезапусти GMod")
    end
    SiliconUI._prompt = f
end

-- Poll events from native module safely on the main Lua thread
hook.Add("Think", "SiliconUI_PollEvents", function()
    if not loaded or not cvEnabled:GetBool() then return end
    local raw = siliconui.PollEvents()
    if not raw or raw == "[]" then return end
    local list = util.JSONToTable(raw)
    if not istable(list) then return end
    for _, ev in ipairs(list) do
        local cbs = eventListeners[ev.layer]
        if cbs then
            for _, fn in ipairs(cbs) do
                ProtectedCall(fn, ev.event, ev.payload)
            end
        end
    end
end)

concommand.Add("siliconui_install", function()
    SiliconUI.ShowInstallPrompt()
end)

concommand.Add("siliconui_stats", function()
    if not SiliconUI.IsAvailable() then
        print("[SiliconUI] Not available:", SiliconUI.LoadError)
        return
    end
    PrintTable(siliconui.GetStats() or {})
end)

cvars.AddChangeCallback("siliconui_enabled", function(_, _, newVal)
    local on = tonumber(newVal) ~= 0
    if on and TryLoadModule() then
        for id in pairs(screens) do
            SiliconUI.MountScreen(id)
        end
    elseif loaded then
        for id in pairs(screens) do
            siliconui.SetVisible(id, false)
        end
        siliconui.SetFocus(false)
    end
end, "SiliconUI_Toggle")

hook.Add("InitPostEntity", "SiliconUI_InitCheck", function()
    TryLoadModule()
end)
