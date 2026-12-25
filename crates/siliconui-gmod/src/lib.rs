#[cfg(target_os = "windows")]
mod backend_dx9;
#[cfg(target_os = "linux")]
mod backend_gl;
mod lua_ffi;

use lua_ffi::{lua_State, LUA_GLOBALSINDEX, LUA_TBOOLEAN, LUA_TNUMBER, LUA_TTABLE};
use siliconui_core::SiliconEngine;
use std::ffi::{c_int, CStr};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

const BACKEND_NAME: &str = if cfg!(target_os = "windows") {
    "dx9-win64"
} else if cfg!(target_os = "linux") {
    "gl-linux64"
} else {
    "unknown"
};

struct EngineRuntime {
    engine: Arc<Mutex<SiliconEngine>>,
    stop: Arc<std::sync::atomic::AtomicBool>,
}

static RUNTIME: OnceLock<EngineRuntime> = OnceLock::new();

fn runtime() -> &'static EngineRuntime {
    RUNTIME.get_or_init(|| {
        let engine = Arc::new(Mutex::new(SiliconEngine::new(1280, 720)));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let eng_bg = Arc::clone(&engine);
        let stop_bg = Arc::clone(&stop);

        thread::Builder::new()
            .name("siliconui-worker".to_string())
            .spawn(move || {
                while !stop_bg.load(std::sync::atomic::Ordering::Relaxed) {
                    #[cfg(target_os = "windows")]
                    let (sw, sh) = backend_dx9::screen_size();
                    #[cfg(not(target_os = "windows"))]
                    let (sw, sh) = (1280u32, 720u32);

                    let (animating, rendered) = if let Ok(mut eng) = eng_bg.lock() {
                        if sw >= 16 && sh >= 16 {
                            eng.resize(sw, sh);
                        }
                        let anim = eng.tick_animations();
                        (anim, eng.render_frame())
                    } else {
                        (false, None)
                    };

                    if let Some(frame) = rendered {
                        #[cfg(target_os = "windows")]
                        if let Ok(mut shared) = backend_dx9::shared().lock() {
                            shared.width = frame.width;
                            shared.height = frame.height;
                            shared.pixels_rgba = frame.pixels_rgba;
                            shared.blur_regions = frame.blur_regions;
                            shared.visible = true;
                            shared.generation = shared.generation.wrapping_add(1);
                        }
                        #[cfg(not(target_os = "windows"))]
                        let _ = frame;
                        thread::sleep(Duration::from_millis(if animating { 16 } else { 2 }));
                    } else {
                        // Static UI: sleep completely (0.0 ms CPU impact)
                        thread::sleep(Duration::from_millis(8));
                    }
                }
            })
            .ok();

        EngineRuntime { engine, stop }
    })
}

unsafe fn opt_str(l: *mut lua_State, idx: c_int) -> Option<String> {
    let api = lua_ffi::get();
    if (api.lua_gettop)(l) < idx {
        return None;
    }
    lua_ffi::get_str(l, idx).map(|s| s.to_string())
}

unsafe extern "C" fn fn_version(l: *mut lua_State) -> c_int {
    lua_ffi::push_str(l, siliconui_core::ENGINE_VERSION);
    1
}

unsafe extern "C" fn fn_backend(l: *mut lua_State) -> c_int {
    lua_ffi::push_str(l, BACKEND_NAME);
    1
}

unsafe extern "C" fn fn_load_font(l: *mut lua_State) -> c_int {
    let api = lua_ffi::get();
    let Some(name) = opt_str(l, 1) else {
        (api.lua_pushboolean)(l, 0);
        return 1;
    };
    let Some(raw) = lua_ffi::get_bytes(l, 2) else {
        (api.lua_pushboolean)(l, 0);
        return 1;
    };
    let ok = runtime()
        .engine
        .lock()
        .map(|mut e| e.load_font(&name, raw).is_ok())
        .unwrap_or(false);
    (api.lua_pushboolean)(l, if ok { 1 } else { 0 });
    1
}

unsafe extern "C" fn fn_load_asset(l: *mut lua_State) -> c_int {
    let api = lua_ffi::get();
    let Some(uri) = opt_str(l, 1) else {
        (api.lua_pushboolean)(l, 0);
        return 1;
    };
    let Some(raw) = lua_ffi::get_bytes(l, 2) else {
        (api.lua_pushboolean)(l, 0);
        return 1;
    };
    let ok = runtime()
        .engine
        .lock()
        .map(|mut e| e.load_asset(&uri, raw).is_ok())
        .unwrap_or(false);
    (api.lua_pushboolean)(l, if ok { 1 } else { 0 });
    1
}

unsafe extern "C" fn fn_mount(l: *mut lua_State) -> c_int {
    let api = lua_ffi::get();
    let Some(id) = opt_str(l, 1) else {
        return 0;
    };
    let Some(html) = opt_str(l, 2) else {
        return 0;
    };
    let mut z = 10i32;
    let mut interactive = false;
    if (api.lua_gettop)(l) >= 3 && (api.lua_type)(l, 3) == LUA_TTABLE {
        (api.lua_getfield)(l, 3, b"z\0".as_ptr() as *const _);
        if (api.lua_type)(l, -1) == LUA_TNUMBER {
            z = (api.lua_tonumber)(l, -1) as i32;
        }
        (api.lua_settop)(l, -2);

        (api.lua_getfield)(l, 3, b"interactive\0".as_ptr() as *const _);
        if (api.lua_type)(l, -1) == LUA_TBOOLEAN {
            interactive = (api.lua_toboolean)(l, -1) != 0;
        }
        (api.lua_settop)(l, -2);
    }
    if let Ok(mut e) = runtime().engine.lock() {
        e.mount(&id, &html, z, interactive);
    }
    0
}

unsafe extern "C" fn fn_unmount(l: *mut lua_State) -> c_int {
    if let Some(id) = opt_str(l, 1) {
        if let Ok(mut e) = runtime().engine.lock() {
            e.unmount(&id);
        }
    }
    0
}

unsafe extern "C" fn fn_set_state(l: *mut lua_State) -> c_int {
    if let (Some(id), Some(json)) = (opt_str(l, 1), opt_str(l, 2)) {
        if let Ok(mut e) = runtime().engine.lock() {
            e.set_state(&id, &json);
        }
    }
    0
}

unsafe extern "C" fn fn_set_visible(l: *mut lua_State) -> c_int {
    let api = lua_ffi::get();
    if let Some(id) = opt_str(l, 1) {
        let on = (api.lua_toboolean)(l, 2) != 0;
        if let Ok(mut e) = runtime().engine.lock() {
            e.set_visible(&id, on);
        }
    }
    0
}

unsafe extern "C" fn fn_set_focus(l: *mut lua_State) -> c_int {
    let api = lua_ffi::get();
    let on = (api.lua_toboolean)(l, 1) != 0;
    #[cfg(target_os = "windows")]
    backend_dx9::set_focus(on);
    0
}

unsafe extern "C" fn fn_poll_events(l: *mut lua_State) -> c_int {
    #[cfg(target_os = "windows")]
    let raw_events = backend_dx9::take_input_events();
    let json = if let Ok(mut e) = runtime().engine.lock() {
        #[cfg(target_os = "windows")]
        for ev in raw_events {
            match ev {
                backend_dx9::RawInputEvent::MouseMove { x, y } => e.on_mouse_move(x, y),
                backend_dx9::RawInputEvent::MouseDown { button, x, y } => e.on_mouse_down(button, x, y),
                backend_dx9::RawInputEvent::MouseUp { button, .. } => e.on_mouse_up(button),
                backend_dx9::RawInputEvent::Wheel { delta, x, y } => e.on_wheel(delta, x, y),
                backend_dx9::RawInputEvent::KeyDown { vk, .. } => e.on_key_down(vk),
                backend_dx9::RawInputEvent::KeyUp { .. } => {}
                backend_dx9::RawInputEvent::Char { ch } => e.on_char(ch),
            }
        }
        let ui_events = e.poll_events();
        serde_json::to_string(&ui_events).unwrap_or_else(|_| "[]".to_string())
    } else {
        "[]".to_string()
    };
    lua_ffi::push_str(l, &json);
    1
}

unsafe extern "C" fn fn_validate(l: *mut lua_State) -> c_int {
    let json = if let Some(id) = opt_str(l, 1) {
        if let Ok(e) = runtime().engine.lock() {
            let diags = e.validate(&id);
            serde_json::to_string(&diags).unwrap_or_else(|_| "[]".to_string())
        } else {
            "[]".to_string()
        }
    } else {
        "[]".to_string()
    };
    lua_ffi::push_str(l, &json);
    1
}

unsafe extern "C" fn fn_get_stats(l: *mut lua_State) -> c_int {
    let api = lua_ffi::get();
    let (w, h, frames, regions, ph, pxh, sch, sh_ok) = {
        #[cfg(target_os = "windows")]
        {
            let (w, h) = backend_dx9::screen_size();
            let frames = backend_dx9::frame_count();
            let (ph, pxh, sch, sh_ok) = backend_dx9::diag_stats();
            let regions = backend_dx9::shared()
                .lock()
                .map(|s| s.blur_regions.len())
                .unwrap_or(0);
            (w, h, frames, regions, ph, pxh, sch, sh_ok)
        }
        #[cfg(not(target_os = "windows"))]
        {
            (0u32, 0u32, 0u64, 0usize, 0u64, 0u64, 0u64, false)
        }
    };
    let est = runtime()
        .engine
        .lock()
        .map(|e| e.stats())
        .unwrap_or_default();

    (api.lua_createtable)(l, 0, 12);
    (api.lua_pushnumber)(l, w as f64);
    (api.lua_setfield)(l, -2, b"width\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, h as f64);
    (api.lua_setfield)(l, -2, b"height\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, frames as f64);
    (api.lua_setfield)(l, -2, b"frames\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, regions as f64);
    (api.lua_setfield)(l, -2, b"blur_regions\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, est.layout_ms as f64);
    (api.lua_setfield)(l, -2, b"layout_ms\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, est.paint_ms as f64);
    (api.lua_setfield)(l, -2, b"paint_ms\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, est.layer_count as f64);
    (api.lua_setfield)(l, -2, b"layer_count\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, est.ram_kb as f64);
    (api.lua_setfield)(l, -2, b"ram_kb\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, ph as f64);
    (api.lua_setfield)(l, -2, b"present_hits\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, pxh as f64);
    (api.lua_setfield)(l, -2, b"present_ex_hits\0".as_ptr() as *const _);
    (api.lua_pushnumber)(l, sch as f64);
    (api.lua_setfield)(l, -2, b"swapchain_hits\0".as_ptr() as *const _);
    (api.lua_pushboolean)(l, if sh_ok { 1 } else { 0 });
    (api.lua_setfield)(l, -2, b"shaders_ok\0".as_ptr() as *const _);
    1
}

unsafe extern "C" fn fn_save_debug_frame(l: *mut lua_State) -> c_int {
    if let Some(path) = opt_str(l, 1) {
        #[cfg(target_os = "windows")]
        backend_dx9::request_capture(path);
    }
    0
}

unsafe extern "C" fn fn_set_debug_glass(l: *mut lua_State) -> c_int {
    let api = lua_ffi::get();
    let on = (api.lua_toboolean)(l, 1) != 0;
    let x = if (api.lua_gettop)(l) >= 2 { (api.lua_tonumber)(l, 2) as f32 } else { 80.0 };
    let y = if (api.lua_gettop)(l) >= 3 { (api.lua_tonumber)(l, 3) as f32 } else { 80.0 };
    let w = if (api.lua_gettop)(l) >= 4 { (api.lua_tonumber)(l, 4) as f32 } else { 420.0 };
    let h = if (api.lua_gettop)(l) >= 5 { (api.lua_tonumber)(l, 5) as f32 } else { 240.0 };
    let r = if (api.lua_gettop)(l) >= 6 { (api.lua_tonumber)(l, 6) as f32 } else { 24.0 };
    let b = if (api.lua_gettop)(l) >= 7 { (api.lua_tonumber)(l, 7) as f32 } else { 18.0 };
    #[cfg(target_os = "windows")]
    backend_dx9::set_debug_glass(on, x, y, w, h, r, b);
    0
}

#[no_mangle]
pub extern "C" fn gmod13_open(l: *mut lua_State) -> c_int {
    let Some(api) = lua_ffi::init() else {
        return 0;
    };

    let _ = runtime();
    #[cfg(target_os = "windows")]
    let hooked = backend_dx9::install_hooks();
    #[cfg(not(target_os = "windows"))]
    let hooked = false;

    unsafe {
        (api.lua_createtable)(l, 0, 16);
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"Version\0"), Some(fn_version));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"Backend\0"), Some(fn_backend));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"LoadFont\0"), Some(fn_load_font));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"LoadAsset\0"), Some(fn_load_asset));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"Mount\0"), Some(fn_mount));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"Unmount\0"), Some(fn_unmount));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"SetState\0"), Some(fn_set_state));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"SetVisible\0"), Some(fn_set_visible));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"SetFocus\0"), Some(fn_set_focus));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"PollEvents\0"), Some(fn_poll_events));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"Validate\0"), Some(fn_validate));
        lua_ffi::set_fn(l, -2, CStr::from_bytes_with_nul_unchecked(b"GetStats\0"), Some(fn_get_stats));
        lua_ffi::set_fn(
            l,
            -2,
            CStr::from_bytes_with_nul_unchecked(b"SetDebugGlass\0"),
            Some(fn_set_debug_glass),
        );
        lua_ffi::set_fn(
            l,
            -2,
            CStr::from_bytes_with_nul_unchecked(b"SaveDebugFrame\0"),
            Some(fn_save_debug_frame),
        );
        (api.lua_pushboolean)(l, if hooked { 1 } else { 0 });
        (api.lua_setfield)(l, -2, b"Hooked\0".as_ptr() as *const _);
        #[cfg(target_os = "windows")]
        let hook_err = backend_dx9::last_error();
        #[cfg(not(target_os = "windows"))]
        let hook_err = String::new();
        lua_ffi::push_str(l, &hook_err);
        (api.lua_setfield)(l, -2, b"HookError\0".as_ptr() as *const _);
        (api.lua_setfield)(
            l,
            LUA_GLOBALSINDEX,
            CStr::from_bytes_with_nul_unchecked(b"siliconui\0").as_ptr(),
        );
    }

    0
}

#[no_mangle]
pub extern "C" fn gmod13_close(_l: *mut lua_State) -> c_int {
    if let Some(rt) = RUNTIME.get() {
        rt.stop.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    #[cfg(target_os = "windows")]
    backend_dx9::uninstall_hooks();
    0
}
