#![allow(non_camel_case_types, dead_code)]

use std::ffi::{c_char, c_double, c_int, c_void, CStr};
use std::sync::OnceLock;

pub type lua_State = c_void;
pub type lua_CFunction = Option<unsafe extern "C" fn(state: *mut lua_State) -> c_int>;

pub const LUA_GLOBALSINDEX: c_int = -10002;
pub const LUA_TNONE: c_int = -1;
pub const LUA_TNIL: c_int = 0;
pub const LUA_TBOOLEAN: c_int = 1;
pub const LUA_TLIGHTUSERDATA: c_int = 2;
pub const LUA_TNUMBER: c_int = 3;
pub const LUA_TSTRING: c_int = 4;
pub const LUA_TTABLE: c_int = 5;
pub const LUA_TFUNCTION: c_int = 6;

pub struct LuaApi {
    pub lua_gettop: unsafe extern "C" fn(*mut lua_State) -> c_int,
    pub lua_settop: unsafe extern "C" fn(*mut lua_State, c_int),
    pub lua_type: unsafe extern "C" fn(*mut lua_State, c_int) -> c_int,
    pub lua_pushnil: unsafe extern "C" fn(*mut lua_State),
    pub lua_pushboolean: unsafe extern "C" fn(*mut lua_State, c_int),
    pub lua_pushnumber: unsafe extern "C" fn(*mut lua_State, c_double),
    pub lua_pushlstring: unsafe extern "C" fn(*mut lua_State, *const c_char, usize),
    pub lua_pushcclosure: unsafe extern "C" fn(*mut lua_State, lua_CFunction, c_int),
    pub lua_createtable: unsafe extern "C" fn(*mut lua_State, c_int, c_int),
    pub lua_setfield: unsafe extern "C" fn(*mut lua_State, c_int, *const c_char),
    pub lua_getfield: unsafe extern "C" fn(*mut lua_State, c_int, *const c_char),
    pub lua_toboolean: unsafe extern "C" fn(*mut lua_State, c_int) -> c_int,
    pub lua_tonumber: unsafe extern "C" fn(*mut lua_State, c_int) -> c_double,
    pub lua_tolstring: unsafe extern "C" fn(*mut lua_State, c_int, *mut usize) -> *const c_char,
    pub lua_rawseti: unsafe extern "C" fn(*mut lua_State, c_int, c_int),
    pub lua_settable: unsafe extern "C" fn(*mut lua_State, c_int),
    pub lua_gettable: unsafe extern "C" fn(*mut lua_State, c_int),
    pub lua_next: unsafe extern "C" fn(*mut lua_State, c_int) -> c_int,
}

#[cfg(target_os = "windows")]
mod os {
    use std::ffi::{c_char, c_void};

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(lp_module_name: *const c_char) -> *mut c_void;
        fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const c_char) -> *mut c_void;
    }

    pub unsafe fn resolve_symbol(name: &[u8]) -> Option<*mut c_void> {
        let h = GetModuleHandleA(b"lua_shared.dll\0".as_ptr() as *const c_char);
        if h.is_null() {
            return None;
        }
        let p = GetProcAddress(h, name.as_ptr() as *const c_char);
        if p.is_null() {
            None
        } else {
            Some(p)
        }
    }
}

#[cfg(target_os = "linux")]
mod os {
    use std::ffi::{c_char, c_int, c_void};

    const RTLD_LAZY: c_int = 1;
    const RTLD_NOLOAD: c_int = 4;

    extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }

    pub unsafe fn resolve_symbol(name: &[u8]) -> Option<*mut c_void> {
        for lib in [
            b"lua_shared_client.so\0".as_slice(),
            b"lua_shared.so\0".as_slice(),
        ] {
            let h = dlopen(lib.as_ptr() as *const c_char, RTLD_NOLOAD | RTLD_LAZY);
            if !h.is_null() {
                let p = dlsym(h, name.as_ptr() as *const c_char);
                if !p.is_null() {
                    return Some(p);
                }
            }
        }
        None
    }
}

static API: OnceLock<LuaApi> = OnceLock::new();

macro_rules! load_sym {
    ($name:expr, $ty:ty) => {{
        let ptr = os::resolve_symbol($name)?;
        std::mem::transmute::<*mut c_void, $ty>(ptr)
    }};
}

pub fn init() -> Option<&'static LuaApi> {
    if let Some(api) = API.get() {
        return Some(api);
    }
    let loaded = unsafe {
        LuaApi {
            lua_gettop: load_sym!(b"lua_gettop\0", _),
            lua_settop: load_sym!(b"lua_settop\0", _),
            lua_type: load_sym!(b"lua_type\0", _),
            lua_pushnil: load_sym!(b"lua_pushnil\0", _),
            lua_pushboolean: load_sym!(b"lua_pushboolean\0", _),
            lua_pushnumber: load_sym!(b"lua_pushnumber\0", _),
            lua_pushlstring: load_sym!(b"lua_pushlstring\0", _),
            lua_pushcclosure: load_sym!(b"lua_pushcclosure\0", _),
            lua_createtable: load_sym!(b"lua_createtable\0", _),
            lua_setfield: load_sym!(b"lua_setfield\0", _),
            lua_getfield: load_sym!(b"lua_getfield\0", _),
            lua_toboolean: load_sym!(b"lua_toboolean\0", _),
            lua_tonumber: load_sym!(b"lua_tonumber\0", _),
            lua_tolstring: load_sym!(b"lua_tolstring\0", _),
            lua_rawseti: load_sym!(b"lua_rawseti\0", _),
            lua_settable: load_sym!(b"lua_settable\0", _),
            lua_gettable: load_sym!(b"lua_gettable\0", _),
            lua_next: load_sym!(b"lua_next\0", _),
        }
    };
    let _ = API.set(loaded);
    API.get()
}

pub fn get() -> &'static LuaApi {
    API.get().expect("LuaApi not initialized")
}

pub unsafe fn push_str(l: *mut lua_State, s: &str) {
    (get().lua_pushlstring)(l, s.as_ptr() as *const c_char, s.len());
}

pub unsafe fn push_bytes(l: *mut lua_State, b: &[u8]) {
    (get().lua_pushlstring)(l, b.as_ptr() as *const c_char, b.len());
}

pub unsafe fn get_str<'a>(l: *mut lua_State, idx: c_int) -> Option<&'a str> {
    let bytes = get_bytes(l, idx)?;
    std::str::from_utf8(bytes).ok()
}

pub unsafe fn get_bytes<'a>(l: *mut lua_State, idx: c_int) -> Option<&'a [u8]> {
    let api = get();
    if (api.lua_type)(l, idx) != LUA_TSTRING {
        return None;
    }
    let mut len: usize = 0;
    let ptr = (api.lua_tolstring)(l, idx, &mut len);
    if ptr.is_null() {
        return None;
    }
    Some(std::slice::from_raw_parts(ptr as *const u8, len))
}

pub unsafe fn set_fn(l: *mut lua_State, table_idx: c_int, name: &CStr, f: lua_CFunction) {
    let api = get();
    (api.lua_pushcclosure)(l, f, 0);
    (api.lua_setfield)(l, table_idx, name.as_ptr());
}
