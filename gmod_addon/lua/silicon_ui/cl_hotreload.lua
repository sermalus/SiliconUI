if not CLIENT then return end

concommand.Add("siliconui_reload", function()
    if not SiliconUI.IsAvailable() then
        print("[SiliconUI] Module not loaded.")
        return
    end
    local count = 0
    for id in pairs(SiliconUI.GetScreens()) do
        if SiliconUI.MountScreen(id) then
            count = count + 1
            local diags = siliconui.Validate(id)
            if diags and diags ~= "[]" then
                print("[SiliconUI] Validate " .. id .. ": " .. diags)
            end
        end
    end
    print(string.format("[SiliconUI] Hot-reloaded %d screen(s).", count))
end)
