#![cfg(target_os = "windows")]

use minhook::MinHook;
use siliconui_core::BackdropBlurRegion;
use std::collections::HashSet;
use std::ffi::{c_char, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicPtr, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use windows::core::{Interface, HRESULT, PCSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct3D9::{
    Direct3DCreate9, Direct3DCreate9Ex, IDirect3DDevice9, IDirect3DDevice9Ex,
    IDirect3DDevice9_Vtbl, IDirect3DPixelShader9, IDirect3DStateBlock9, IDirect3DSurface9,
    IDirect3DSwapChain9, IDirect3DTexture9, IDirect3DVertexDeclaration9, IDirect3DVertexShader9,
    D3DADAPTER_DEFAULT, D3DBACKBUFFER_TYPE_MONO, D3DBLEND_INVSRCALPHA, D3DBLEND_ONE,
    D3DBLEND_SRCALPHA, D3DDECLMETHOD_DEFAULT, D3DDECLUSAGE_POSITION, D3DDECLUSAGE_TEXCOORD,
    D3DDECLTYPE_FLOAT2, D3DDECLTYPE_FLOAT3, D3DDEVICE_CREATION_PARAMETERS, D3DDEVTYPE_HAL,
    D3DDISPLAYMODEEX, D3DFMT_A8R8G8B8, D3DFMT_UNKNOWN, D3DFMT_X8R8G8B8, D3DLOCKED_RECT,
    D3DLOCK_DISCARD, D3DPOOL_DEFAULT, D3DPRESENT_PARAMETERS, D3DPT_TRIANGLELIST,
    D3DRS_ALPHABLENDENABLE, D3DRS_ALPHATESTENABLE, D3DRS_BLENDOP, D3DRS_CLIPPLANEENABLE,
    D3DRS_COLORWRITEENABLE, D3DRS_CULLMODE, D3DRS_DESTBLEND, D3DRS_FOGENABLE, D3DRS_LIGHTING,
    D3DRS_MULTISAMPLEANTIALIAS, D3DRS_SCISSORTESTENABLE, D3DRS_SEPARATEALPHABLENDENABLE,
    D3DRS_SRCBLEND, D3DRS_SRGBWRITEENABLE, D3DRS_STENCILENABLE, D3DRS_ZENABLE, D3DRS_ZWRITEENABLE,
    D3DSAMP_ADDRESSU, D3DSAMP_ADDRESSV, D3DSAMP_MAGFILTER, D3DSAMP_MINFILTER, D3DSAMP_MIPFILTER,
    D3DSAMP_SRGBTEXTURE,
    D3DBLENDOP_ADD, D3DSBT_ALL, D3DSURFACE_DESC, D3DSWAPEFFECT_DISCARD, D3DTADDRESS_CLAMP, D3DTEXF_LINEAR,
    D3DTEXF_NONE, D3DUSAGE_DYNAMIC, D3DUSAGE_RENDERTARGET, D3DVERTEXELEMENT9, D3DVIEWPORT9,
    D3D_SDK_VERSION,
};
use windows::Win32::Graphics::Gdi::RGNDATA;
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleA, GetModuleHandleW, GetProcAddress, LoadLibraryA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, CreateWindowExW, DefWindowProcW, DestroyWindow, SetWindowLongPtrW,
    GWLP_WNDPROC, WM_CHAR, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WS_POPUP,
};

const HLSL_SRC: &str = include_str!("../../../shaders/kawase_dx9.hlsl");

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum RawInputEvent {
    MouseMove { x: f32, y: f32 },
    MouseDown { button: u8, x: f32, y: f32 },
    MouseUp { button: u8, x: f32, y: f32 },
    Wheel { delta: f32, x: f32, y: f32 },
    KeyDown { vk: u32, repeat: bool },
    KeyUp { vk: u32 },
    Char { ch: char },
}

pub struct SharedRenderState {
    pub width: u32,
    pub height: u32,
    pub pixels_rgba: Vec<u8>,
    pub blur_regions: Vec<BackdropBlurRegion>,
    pub generation: u64,
    pub visible: bool,
}

impl Default for SharedRenderState {
    fn default() -> Self {
        Self {
            width: 0,
            height: 0,
            pixels_rgba: Vec::new(),
            blur_regions: Vec::new(),
            generation: 0,
            visible: true,
        }
    }
}

static SHARED: OnceLock<Mutex<SharedRenderState>> = OnceLock::new();
static INPUT_QUEUE: OnceLock<Mutex<Vec<RawInputEvent>>> = OnceLock::new();
static FOCUS_ACTIVE: AtomicBool = AtomicBool::new(false);
static HOOK_INSTALLED: AtomicBool = AtomicBool::new(false);

static ORIG_PRESENT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_RESET: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_PRESENT_EX: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_RESET_EX: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
static ORIG_SC_PRESENT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

static GAME_HWND: AtomicIsize = AtomicIsize::new(0);
static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);
static PENDING_HIGH_SURROGATE: std::sync::atomic::AtomicU16 =
    std::sync::atomic::AtomicU16::new(0);

static LAST_SCREEN_W: AtomicU64 = AtomicU64::new(0);
static LAST_SCREEN_H: AtomicU64 = AtomicU64::new(0);
static LAST_UPLOADED_GEN: AtomicU64 = AtomicU64::new(0);
static FRAME_COUNT: AtomicU64 = AtomicU64::new(0);
static PRESENT_HITS: AtomicU64 = AtomicU64::new(0);
static PRESENT_EX_HITS: AtomicU64 = AtomicU64::new(0);
static SWAPCHAIN_HITS: AtomicU64 = AtomicU64::new(0);
static SHADERS_OK: AtomicBool = AtomicBool::new(false);
static LAST_ERROR: OnceLock<Mutex<String>> = OnceLock::new();
static CAPTURE_PATH: OnceLock<Mutex<Option<String>>> = OnceLock::new();

pub fn request_capture(path: String) {
    if let Ok(mut slot) = CAPTURE_PATH.get_or_init(|| Mutex::new(None)).lock() {
        *slot = Some(path);
    }
}

unsafe fn maybe_capture_backbuffer(dev: &IDirect3DDevice9, bb: &IDirect3DSurface9, w: u32, h: u32, fmt: windows::Win32::Graphics::Direct3D9::D3DFORMAT) {
    let path_opt = CAPTURE_PATH
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|mut s| s.take());
    let Some(path) = path_opt else {
        return;
    };
    let mut sysmem: Option<IDirect3DSurface9> = None;
    if dev
        .CreateOffscreenPlainSurface(
            w,
            h,
            fmt,
            windows::Win32::Graphics::Direct3D9::D3DPOOL_SYSTEMMEM,
            &mut sysmem,
            ptr::null_mut(),
        )
        .is_err()
    {
        return;
    }
    let Some(surf) = sysmem else {
        return;
    };
    if dev.GetRenderTargetData(bb, &surf).is_err() {
        return;
    }
    let mut locked = D3DLOCKED_RECT::default();
    if surf.LockRect(&mut locked, ptr::null(), 0x0010 /* D3DLOCK_READONLY */).is_err() {
        return;
    }
    let pitch = locked.Pitch as usize;
    let base = locked.pBits as *const u8;
    let mut img = image::RgbaImage::new(w, h);
    for y in 0..h {
        let row = std::slice::from_raw_parts(base.add(y as usize * pitch), w as usize * 4);
        for x in 0..w {
            let i = x as usize * 4;
            // DX9 X8R8G8B8 / A8R8G8B8 -> BGRA
            img.put_pixel(x, y, image::Rgba([row[i + 2], row[i + 1], row[i], 255]));
        }
    }
    let _ = surf.UnlockRect();
    let _ = img.save(&path);
}

thread_local! {
    static IN_HOOK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn shared() -> &'static Mutex<SharedRenderState> {
    SHARED.get_or_init(|| Mutex::new(SharedRenderState::default()))
}

pub fn input_queue() -> &'static Mutex<Vec<RawInputEvent>> {
    INPUT_QUEUE.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn set_focus(active: bool) {
    FOCUS_ACTIVE.store(active, Ordering::Release);
}

pub fn screen_size() -> (u32, u32) {
    (
        LAST_SCREEN_W.load(Ordering::Relaxed) as u32,
        LAST_SCREEN_H.load(Ordering::Relaxed) as u32,
    )
}

pub fn frame_count() -> u64 {
    FRAME_COUNT.load(Ordering::Relaxed)
}

pub fn diag_stats() -> (u64, u64, u64, bool) {
    (
        PRESENT_HITS.load(Ordering::Relaxed),
        PRESENT_EX_HITS.load(Ordering::Relaxed),
        SWAPCHAIN_HITS.load(Ordering::Relaxed),
        SHADERS_OK.load(Ordering::Relaxed),
    )
}

pub fn last_error() -> String {
    LAST_ERROR
        .get_or_init(|| Mutex::new(String::new()))
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

fn set_error(msg: impl Into<String>) {
    if let Ok(mut s) = LAST_ERROR.get_or_init(|| Mutex::new(String::new())).lock() {
        *s = msg.into();
    }
}

#[allow(dead_code)]
pub fn take_input_events() -> Vec<RawInputEvent> {
    if let Ok(mut q) = input_queue().lock() {
        std::mem::take(&mut *q)
    } else {
        Vec::new()
    }
}

pub fn set_debug_glass(enabled: bool, x: f32, y: f32, w: f32, h: f32, r: f32, blur: f32) {
    if let Ok(mut s) = shared().lock() {
        s.blur_regions.clear();
        if enabled {
            s.blur_regions.push(BackdropBlurRegion {
                x,
                y,
                w,
                h,
                radius: [r, r, r, r],
                blur_px: blur,
                saturate: 1.25,
                brightness: 0.92,
                tint: [0.06, 0.07, 0.09, 0.42],
                noise_alpha: 0.035,
            });
            s.visible = true;
        }
        s.generation = s.generation.wrapping_add(1);
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct QuadVertex {
    x: f32,
    y: f32,
    z: f32,
    u: f32,
    v: f32,
}

fn make_fullscreen_quad(target_w: f32, target_h: f32) -> [QuadVertex; 6] {
    let ox = -1.0 / target_w.max(1.0);
    let oy = 1.0 / target_h.max(1.0);
    let l = -1.0 + ox;
    let r = 1.0 + ox;
    let t = 1.0 + oy;
    let b = -1.0 + oy;
    [
        QuadVertex { x: l, y: t, z: 0.0, u: 0.0, v: 0.0 },
        QuadVertex { x: r, y: t, z: 0.0, u: 1.0, v: 0.0 },
        QuadVertex { x: r, y: b, z: 0.0, u: 1.0, v: 1.0 },
        QuadVertex { x: l, y: t, z: 0.0, u: 0.0, v: 0.0 },
        QuadVertex { x: r, y: b, z: 0.0, u: 1.0, v: 1.0 },
        QuadVertex { x: l, y: b, z: 0.0, u: 0.0, v: 1.0 },
    ]
}

struct D3DResources {
    device_ptr: usize,
    bb_w: u32,
    bb_h: u32,
    bb_fmt: windows::Win32::Graphics::Direct3D9::D3DFORMAT,
    scene_copy: Option<IDirect3DTexture9>,
    blur_half: Option<IDirect3DTexture9>,
    blur_quarter_a: Option<IDirect3DTexture9>,
    blur_quarter_b: Option<IDirect3DTexture9>,
    ui_tex: Option<IDirect3DTexture9>,
    ui_tex_w: u32,
    ui_tex_h: u32,
    ui_uploaded_gen: u64,
    vs_screen: Option<IDirect3DVertexShader9>,
    ps_kawase_down: Option<IDirect3DPixelShader9>,
    ps_kawase_up: Option<IDirect3DPixelShader9>,
    ps_glass: Option<IDirect3DPixelShader9>,
    ps_composite: Option<IDirect3DPixelShader9>,
    vdecl: Option<IDirect3DVertexDeclaration9>,
    state_block: Option<IDirect3DStateBlock9>,
    shaders_failed: bool,
}

unsafe impl Send for D3DResources {}

impl Default for D3DResources {
    fn default() -> Self {
        Self {
            device_ptr: 0,
            bb_w: 0,
            bb_h: 0,
            bb_fmt: D3DFMT_A8R8G8B8,
            scene_copy: None,
            blur_half: None,
            blur_quarter_a: None,
            blur_quarter_b: None,
            ui_tex: None,
            ui_tex_w: 0,
            ui_tex_h: 0,
            ui_uploaded_gen: 0,
            vs_screen: None,
            ps_kawase_down: None,
            ps_kawase_up: None,
            ps_glass: None,
            ps_composite: None,
            vdecl: None,
            state_block: None,
            shaders_failed: false,
        }
    }
}

impl D3DResources {
    fn release_default_pool(&mut self) {
        self.scene_copy = None;
        self.blur_half = None;
        self.blur_quarter_a = None;
        self.blur_quarter_b = None;
        self.ui_tex = None;
        self.ui_tex_w = 0;
        self.ui_tex_h = 0;
        self.ui_uploaded_gen = 0;
        LAST_UPLOADED_GEN.store(0, Ordering::Release);
        self.state_block = None;
    }

    fn release_all(&mut self) {
        self.release_default_pool();
        self.vs_screen = None;
        self.ps_kawase_down = None;
        self.ps_kawase_up = None;
        self.ps_glass = None;
        self.ps_composite = None;
        self.vdecl = None;
        self.device_ptr = 0;
        self.shaders_failed = false;
        SHADERS_OK.store(false, Ordering::Release);
    }
}

static RESOURCES: OnceLock<Mutex<D3DResources>> = OnceLock::new();

fn resources() -> &'static Mutex<D3DResources> {
    RESOURCES.get_or_init(|| Mutex::new(D3DResources::default()))
}

type D3DCompileFn = unsafe extern "system" fn(
    p_src_data: *const c_void,
    src_data_size: usize,
    p_source_name: *const c_char,
    p_defines: *const c_void,
    p_include: *const c_void,
    p_entrypoint: *const c_char,
    p_target: *const c_char,
    flags1: u32,
    flags2: u32,
    pp_code: *mut *mut c_void,
    pp_error_msgs: *mut *mut c_void,
) -> i32;

unsafe fn get_d3d_compile() -> Option<D3DCompileFn> {
    static FN_CACHE: OnceLock<Option<D3DCompileFn>> = OnceLock::new();
    *FN_CACHE.get_or_init(|| {
        for dll in [
            b"d3dcompiler_47.dll\0".as_slice(),
            b"d3dcompiler_43.dll\0".as_slice(),
        ] {
            let mut h = GetModuleHandleA(PCSTR(dll.as_ptr())).ok();
            if h.is_none() {
                h = LoadLibraryA(PCSTR(dll.as_ptr())).ok();
            }
            if let Some(module) = h {
                if let Some(p) = GetProcAddress(module, PCSTR(b"D3DCompile\0".as_ptr())) {
                    return Some(std::mem::transmute::<_, D3DCompileFn>(p));
                }
            }
        }
        None
    })
}

unsafe fn compile_hlsl(entry: &[u8], target: &[u8]) -> Option<Vec<u32>> {
    let compile = get_d3d_compile()?;
    let mut blob: *mut c_void = ptr::null_mut();
    let mut errs: *mut c_void = ptr::null_mut();
    let flags1 = 1 << 15;
    let hr = compile(
        HLSL_SRC.as_ptr() as *const c_void,
        HLSL_SRC.len(),
        b"kawase_dx9.hlsl\0".as_ptr() as *const c_char,
        ptr::null(),
        ptr::null(),
        entry.as_ptr() as *const c_char,
        target.as_ptr() as *const c_char,
        flags1,
        0,
        &mut blob,
        &mut errs,
    );
    if !errs.is_null() {
        let vt = *(errs as *const *const usize);
        let release: unsafe extern "system" fn(*mut c_void) -> u32 =
            std::mem::transmute(vt.add(2).read());
        release(errs);
    }
    if hr < 0 || blob.is_null() {
        return None;
    }
    let vt = *(blob as *const *const usize);
    let get_ptr: unsafe extern "system" fn(*mut c_void) -> *const c_void =
        std::mem::transmute(vt.add(3).read());
    let get_sz: unsafe extern "system" fn(*mut c_void) -> usize =
        std::mem::transmute(vt.add(4).read());
    let release: unsafe extern "system" fn(*mut c_void) -> u32 =
        std::mem::transmute(vt.add(2).read());

    let p = get_ptr(blob) as *const u8;
    let sz = get_sz(blob);
    let mut words = vec![0u32; (sz + 3) / 4];
    ptr::copy_nonoverlapping(p, words.as_mut_ptr() as *mut u8, sz);
    release(blob);
    Some(words)
}

unsafe fn ensure_shaders(dev: &IDirect3DDevice9, res: &mut D3DResources) -> bool {
    if res.vs_screen.is_some()
        && res.ps_kawase_down.is_some()
        && res.ps_kawase_up.is_some()
        && res.ps_glass.is_some()
        && res.ps_composite.is_some()
        && res.vdecl.is_some()
    {
        return true;
    }
    if res.shaders_failed {
        return false;
    }

    let (Some(vs_b), Some(down_b), Some(up_b), Some(glass_b), Some(comp_b)) = (
        compile_hlsl(b"VS_Screen\0", b"vs_3_0\0"),
        compile_hlsl(b"PS_KawaseDown\0", b"ps_3_0\0"),
        compile_hlsl(b"PS_KawaseUp\0", b"ps_3_0\0"),
        compile_hlsl(b"PS_GlassMask\0", b"ps_3_0\0"),
        compile_hlsl(b"PS_Composite\0", b"ps_3_0\0"),
    ) else {
        res.shaders_failed = true;
        SHADERS_OK.store(false, Ordering::Release);
        return false;
    };

    let elems = [
        D3DVERTEXELEMENT9 {
            Stream: 0,
            Offset: 0,
            Type: D3DDECLTYPE_FLOAT3.0 as u8,
            Method: D3DDECLMETHOD_DEFAULT.0 as u8,
            Usage: D3DDECLUSAGE_POSITION.0 as u8,
            UsageIndex: 0,
        },
        D3DVERTEXELEMENT9 {
            Stream: 0,
            Offset: 12,
            Type: D3DDECLTYPE_FLOAT2.0 as u8,
            Method: D3DDECLMETHOD_DEFAULT.0 as u8,
            Usage: D3DDECLUSAGE_TEXCOORD.0 as u8,
            UsageIndex: 0,
        },
        D3DVERTEXELEMENT9 {
            Stream: 0xFF,
            Offset: 0,
            Type: 17,
            Method: 0,
            Usage: 0,
            UsageIndex: 0,
        },
    ];

    let vs = dev.CreateVertexShader(vs_b.as_ptr()).ok();
    let pd = dev.CreatePixelShader(down_b.as_ptr()).ok();
    let pu = dev.CreatePixelShader(up_b.as_ptr()).ok();
    let pg = dev.CreatePixelShader(glass_b.as_ptr()).ok();
    let pc = dev.CreatePixelShader(comp_b.as_ptr()).ok();
    let vd = dev.CreateVertexDeclaration(elems.as_ptr()).ok();

    if vs.is_none() || pd.is_none() || pu.is_none() || pg.is_none() || pc.is_none() || vd.is_none()
    {
        res.shaders_failed = true;
        SHADERS_OK.store(false, Ordering::Release);
        return false;
    }

    res.vs_screen = vs;
    res.ps_kawase_down = pd;
    res.ps_kawase_up = pu;
    res.ps_glass = pg;
    res.ps_composite = pc;
    res.vdecl = vd;
    SHADERS_OK.store(true, Ordering::Release);
    true
}

unsafe fn create_rt(
    dev: &IDirect3DDevice9,
    w: u32,
    h: u32,
    fmt: windows::Win32::Graphics::Direct3D9::D3DFORMAT,
) -> Option<IDirect3DTexture9> {
    let mut tex: Option<IDirect3DTexture9> = None;
    let hr = dev.CreateTexture(
        w.max(1),
        h.max(1),
        1,
        D3DUSAGE_RENDERTARGET as u32,
        fmt,
        D3DPOOL_DEFAULT,
        &mut tex,
        ptr::null_mut(),
    );
    if hr.is_ok() {
        tex
    } else {
        None
    }
}

unsafe fn ensure_targets(
    dev: &IDirect3DDevice9,
    res: &mut D3DResources,
    bb_w: u32,
    bb_h: u32,
    fmt: windows::Win32::Graphics::Direct3D9::D3DFORMAT,
) -> bool {
    let need_fmt = if fmt == D3DFMT_A8R8G8B8 {
        D3DFMT_A8R8G8B8
    } else {
        D3DFMT_X8R8G8B8
    };
    if res.bb_w != bb_w || res.bb_h != bb_h || res.bb_fmt != need_fmt || res.blur_half.is_none() {
        res.scene_copy = None;
        res.blur_half = None;
        res.blur_quarter_a = None;
        res.blur_quarter_b = None;
        res.bb_w = bb_w;
        res.bb_h = bb_h;
        res.bb_fmt = need_fmt;
        let hw = (bb_w / 2).max(1);
        let hh = (bb_h / 2).max(1);
        let qw = (bb_w / 4).max(1);
        let qh = (bb_h / 4).max(1);
        res.scene_copy = create_rt(dev, bb_w, bb_h, need_fmt);
        res.blur_half = create_rt(dev, hw, hh, need_fmt);
        res.blur_quarter_a = create_rt(dev, qw, qh, need_fmt);
        res.blur_quarter_b = create_rt(dev, qw, qh, need_fmt);
    }
    if res.state_block.is_none() {
        res.state_block = dev.CreateStateBlock(D3DSBT_ALL).ok();
    }
    res.blur_half.is_some()
        && res.blur_quarter_a.is_some()
        && res.blur_quarter_b.is_some()
        && res.state_block.is_some()
}

unsafe fn set_rt_viewport(dev: &IDirect3DDevice9, surf: &IDirect3DSurface9, w: u32, h: u32) {
    let _ = dev.SetRenderTarget(0, surf);
    let vp = D3DVIEWPORT9 {
        X: 0,
        Y: 0,
        Width: w,
        Height: h,
        MinZ: 0.0,
        MaxZ: 1.0,
    };
    let _ = dev.SetViewport(&vp);
}

unsafe fn set_clean_render_states(dev: &IDirect3DDevice9) {
    let _ = dev.SetRenderState(D3DRS_ZENABLE, 0);
    let _ = dev.SetRenderState(D3DRS_ZWRITEENABLE, 0);
    let _ = dev.SetRenderState(D3DRS_CULLMODE, 1);
    let _ = dev.SetRenderState(D3DRS_LIGHTING, 0);
    let _ = dev.SetRenderState(D3DRS_FOGENABLE, 0);
    let _ = dev.SetRenderState(D3DRS_ALPHATESTENABLE, 0);
    let _ = dev.SetRenderState(D3DRS_STENCILENABLE, 0);
    let _ = dev.SetRenderState(D3DRS_SCISSORTESTENABLE, 0);
    let _ = dev.SetRenderState(D3DRS_SRGBWRITEENABLE, 0);
    let _ = dev.SetRenderState(D3DRS_MULTISAMPLEANTIALIAS, 0);
    let _ = dev.SetRenderState(D3DRS_SEPARATEALPHABLENDENABLE, 0);
    let _ = dev.SetRenderState(D3DRS_BLENDOP, D3DBLENDOP_ADD.0 as u32);
    let _ = dev.SetRenderState(D3DRS_CLIPPLANEENABLE, 0);
    let _ = dev.SetRenderState(D3DRS_COLORWRITEENABLE, 0x0F);
    let _ = dev.SetSamplerState(0, D3DSAMP_ADDRESSU, D3DTADDRESS_CLAMP.0 as u32);
    let _ = dev.SetSamplerState(0, D3DSAMP_ADDRESSV, D3DTADDRESS_CLAMP.0 as u32);
    let _ = dev.SetSamplerState(0, D3DSAMP_MINFILTER, D3DTEXF_LINEAR.0 as u32);
    let _ = dev.SetSamplerState(0, D3DSAMP_MAGFILTER, D3DTEXF_LINEAR.0 as u32);
    let _ = dev.SetSamplerState(0, D3DSAMP_MIPFILTER, D3DTEXF_NONE.0 as u32);
    let _ = dev.SetSamplerState(0, D3DSAMP_SRGBTEXTURE, 0);
}

unsafe fn draw_fullscreen(dev: &IDirect3DDevice9, w: u32, h: u32) {
    let verts = make_fullscreen_quad(w as f32, h as f32);
    let _ = dev.DrawPrimitiveUP(
        D3DPT_TRIANGLELIST,
        2,
        verts.as_ptr() as *const c_void,
        std::mem::size_of::<QuadVertex>() as u32,
    );
}

unsafe fn upload_ui_texture(
    dev: &IDirect3DDevice9,
    res: &mut D3DResources,
    w: u32,
    h: u32,
    rgba: &[u8],
    gen: u64,
) -> bool {
    if w == 0 || h == 0 || rgba.len() < (w as usize * h as usize * 4) {
        return false;
    }
    if res.ui_tex.is_none() || res.ui_tex_w != w || res.ui_tex_h != h {
        res.ui_tex = None;
        let mut tex: Option<IDirect3DTexture9> = None;
        if dev
            .CreateTexture(
                w,
                h,
                1,
                D3DUSAGE_DYNAMIC as u32,
                D3DFMT_A8R8G8B8,
                D3DPOOL_DEFAULT,
                &mut tex,
                ptr::null_mut(),
            )
            .is_err()
        {
            return false;
        }
        res.ui_tex = tex;
        res.ui_tex_w = w;
        res.ui_tex_h = h;
        res.ui_uploaded_gen = 0;
    }
    if res.ui_uploaded_gen == gen {
        return res.ui_tex.is_some();
    }
    let Some(tex) = res.ui_tex.as_ref() else {
        return false;
    };
    let mut locked = D3DLOCKED_RECT::default();
    if tex
        .LockRect(0, &mut locked, ptr::null(), D3DLOCK_DISCARD as u32)
        .is_err()
    {
        return false;
    }
    let pitch = locked.Pitch as usize;
    let dst_base = locked.pBits as *mut u8;
    let row_bytes = (w as usize) * 4;
    for y in 0..(h as usize) {
        let src_row = &rgba[y * row_bytes..(y + 1) * row_bytes];
        let dst_row = std::slice::from_raw_parts_mut(dst_base.add(y * pitch), row_bytes);
        let mut x = 0;
        while x < row_bytes {
            dst_row[x] = src_row[x + 2];
            dst_row[x + 1] = src_row[x + 1];
            dst_row[x + 2] = src_row[x];
            dst_row[x + 3] = src_row[x + 3];
            x += 4;
        }
    }
    let _ = tex.UnlockRect(0);
    res.ui_uploaded_gen = gen;
    LAST_UPLOADED_GEN.store(gen, Ordering::Release);
    true
}

unsafe fn render_overlay(dev: &IDirect3DDevice9) {
    let Ok(bb) = dev.GetBackBuffer(0, 0, D3DBACKBUFFER_TYPE_MONO) else {
        return;
    };
    let mut desc = D3DSURFACE_DESC::default();
    if bb.GetDesc(&mut desc).is_err() {
        return;
    }
    let bb_w = desc.Width;
    let bb_h = desc.Height;
    if bb_w < 16 || bb_h < 16 {
        return;
    }
    LAST_SCREEN_W.store(bb_w as u64, Ordering::Relaxed);
    LAST_SCREEN_H.store(bb_h as u64, Ordering::Relaxed);

    // Grab game HWND for WndProc once
    if GAME_HWND.load(Ordering::Relaxed) == 0 {
        let mut cp = D3DDEVICE_CREATION_PARAMETERS::default();
        if dev.GetCreationParameters(&mut cp).is_ok() && !cp.hFocusWindow.0.is_null() {
            install_wndproc(cp.hFocusWindow);
        }
    }

    let (visible, regions, ui_w, ui_h, ui_gen, ui_pixels) = {
        let Ok(s) = shared().lock() else {
            return;
        };
        if !s.visible {
            return;
        }
        let regions = s.blur_regions.clone();
        let has_ui = s.width > 0 && s.height > 0 && !s.pixels_rgba.is_empty();
        if regions.is_empty() && !has_ui {
            FRAME_COUNT.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let need_clone = has_ui && LAST_UPLOADED_GEN.load(Ordering::Acquire) != s.generation;
        let px = if need_clone {
            Some(s.pixels_rgba.clone())
        } else {
            None
        };
        (s.visible, regions, s.width, s.height, s.generation, px)
    };
    if !visible {
        return;
    }

    let Ok(mut res) = resources().lock() else {
        return;
    };
    let dev_raw = dev.as_raw() as usize;
    if res.device_ptr != dev_raw {
        res.release_all();
        res.device_ptr = dev_raw;
    }

    if !ensure_shaders(dev, &mut res) || !ensure_targets(dev, &mut res, bb_w, bb_h, desc.Format) {
        return;
    }

    let Some(sb) = res.state_block.clone() else {
        return;
    };
    let _ = sb.Capture();

    set_clean_render_states(dev);
    let _ = dev.SetVertexDeclaration(res.vdecl.as_ref());
    let _ = dev.SetVertexShader(res.vs_screen.as_ref());
    let _ = dev.SetTexture(1, None);
    let _ = dev.SetTexture(2, None);

    if !regions.is_empty() {
        let hw = (bb_w / 2).max(1);
        let hh = (bb_h / 2).max(1);
        let qw = (bb_w / 4).max(1);
        let qh = (bb_h / 4).max(1);

        if let (Some(half_t), Some(qa_t), Some(qb_t)) = (
            res.blur_half.clone(),
            res.blur_quarter_a.clone(),
            res.blur_quarter_b.clone(),
        ) {
            if let (Ok(half_s), Ok(qa_s), Ok(qb_s)) = (
                half_t.GetSurfaceLevel(0),
                qa_t.GetSurfaceLevel(0),
                qb_t.GetSurfaceLevel(0),
            ) {
                let copied = dev
                    .StretchRect(&bb, ptr::null(), &half_s, ptr::null(), D3DTEXF_LINEAR)
                    .is_ok();
                let copied = if copied {
                    true
                } else if let Some(sc_t) = res.scene_copy.as_ref() {
                    if let Ok(sc_s) = sc_t.GetSurfaceLevel(0) {
                        dev.StretchRect(&bb, ptr::null(), &sc_s, ptr::null(), D3DTEXF_NONE).is_ok()
                            && dev
                                .StretchRect(&sc_s, ptr::null(), &half_s, ptr::null(), D3DTEXF_LINEAR)
                                .is_ok()
                    } else {
                        false
                    }
                } else {
                    false
                };

                if copied {
                    let _ = dev.SetRenderState(D3DRS_ALPHABLENDENABLE, 0);
                    let max_blur = regions
                        .iter()
                        .map(|r| r.blur_px)
                        .fold(4.0f32, f32::max)
                        .clamp(1.0, 48.0);
                    let offset1 = (max_blur / 10.0).clamp(0.75, 2.5);
                    let offset2 = (max_blur / 6.0).clamp(1.0, 3.5);

                    set_rt_viewport(dev, &qa_s, qw, qh);
                    let _ = dev.SetPixelShader(res.ps_kawase_down.as_ref());
                    let _ = dev.SetTexture(0, &half_t);
                    let c0 = [1.0 / hw as f32, 1.0 / hh as f32, offset1, 0.0];
                    let _ = dev.SetPixelShaderConstantF(0, c0.as_ptr(), 1);
                    draw_fullscreen(dev, qw, qh);

                    set_rt_viewport(dev, &qb_s, qw, qh);
                    let _ = dev.SetTexture(0, &qa_t);
                    let c0 = [1.0 / qw as f32, 1.0 / qh as f32, offset2, 0.0];
                    let _ = dev.SetPixelShaderConstantF(0, c0.as_ptr(), 1);
                    draw_fullscreen(dev, qw, qh);

                    set_rt_viewport(dev, &half_s, hw, hh);
                    let _ = dev.SetPixelShader(res.ps_kawase_up.as_ref());
                    let _ = dev.SetTexture(0, &qb_t);
                    let c0 = [1.0 / qw as f32, 1.0 / qh as f32, offset1, 0.0];
                    let _ = dev.SetPixelShaderConstantF(0, c0.as_ptr(), 1);
                    draw_fullscreen(dev, hw, hh);

                    if max_blur >= 16.0 {
                        set_rt_viewport(dev, &qa_s, qw, qh);
                        let _ = dev.SetPixelShader(res.ps_kawase_down.as_ref());
                        let _ = dev.SetTexture(0, &half_t);
                        let c0 = [1.0 / hw as f32, 1.0 / hh as f32, offset2, 0.0];
                        let _ = dev.SetPixelShaderConstantF(0, c0.as_ptr(), 1);
                        draw_fullscreen(dev, qw, qh);

                        set_rt_viewport(dev, &half_s, hw, hh);
                        let _ = dev.SetPixelShader(res.ps_kawase_up.as_ref());
                        let _ = dev.SetTexture(0, &qa_t);
                        let c0 = [1.0 / qw as f32, 1.0 / qh as f32, offset2, 0.0];
                        let _ = dev.SetPixelShaderConstantF(0, c0.as_ptr(), 1);
                        draw_fullscreen(dev, hw, hh);
                    }

                    set_rt_viewport(dev, &bb, bb_w, bb_h);
                    let _ = dev.SetRenderState(D3DRS_ALPHABLENDENABLE, 1);
                    let _ = dev.SetRenderState(D3DRS_SRCBLEND, D3DBLEND_SRCALPHA.0 as u32);
                    let _ = dev.SetRenderState(D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA.0 as u32);
                    let _ = dev.SetPixelShader(res.ps_glass.as_ref());
                    let _ = dev.SetTexture(0, &half_t);

                    for r in &regions {
                        let c_rect = [r.x, r.y, r.w, r.h];
                        let c_rad = r.radius;
                        let c_scr = [bb_w as f32, bb_h as f32, r.saturate, r.brightness];
                        let c_tint = r.tint;
                        let c_ext = [r.noise_alpha, 1.0, 0.0, 0.0];
                        let _ = dev.SetPixelShaderConstantF(0, c_rect.as_ptr(), 1);
                        let _ = dev.SetPixelShaderConstantF(1, c_rad.as_ptr(), 1);
                        let _ = dev.SetPixelShaderConstantF(2, c_scr.as_ptr(), 1);
                        let _ = dev.SetPixelShaderConstantF(3, c_tint.as_ptr(), 1);
                        let _ = dev.SetPixelShaderConstantF(4, c_ext.as_ptr(), 1);
                        draw_fullscreen(dev, bb_w, bb_h);
                    }
                }
            }
        }
    }

    if let Some(ref px) = ui_pixels {
        upload_ui_texture(dev, &mut res, ui_w, ui_h, px, ui_gen);
    }
    if let Some(ui_t) = res.ui_tex.as_ref() {
        set_rt_viewport(dev, &bb, bb_w, bb_h);
        let _ = dev.SetRenderState(D3DRS_ALPHABLENDENABLE, 1);
        let _ = dev.SetRenderState(D3DRS_SRCBLEND, D3DBLEND_ONE.0 as u32);
        let _ = dev.SetRenderState(D3DRS_DESTBLEND, D3DBLEND_INVSRCALPHA.0 as u32);
        let _ = dev.SetPixelShader(res.ps_composite.as_ref());
        let _ = dev.SetTexture(0, ui_t);
        draw_fullscreen(dev, bb_w, bb_h);
    }

    let _ = sb.Apply();
    maybe_capture_backbuffer(dev, &bb, bb_w, bb_h, desc.Format);
    FRAME_COUNT.fetch_add(1, Ordering::Relaxed);
}

type PresentFn = unsafe extern "system" fn(
    this: *mut c_void,
    src_rect: *const RECT,
    dst_rect: *const RECT,
    dst_wnd: HWND,
    dirty_rgn: *const RGNDATA,
) -> HRESULT;

type ResetFn =
    unsafe extern "system" fn(this: *mut c_void, params: *mut D3DPRESENT_PARAMETERS) -> HRESULT;

type PresentExFn = unsafe extern "system" fn(
    this: *mut c_void,
    src_rect: *const RECT,
    dst_rect: *const RECT,
    dst_wnd: HWND,
    dirty_rgn: *const RGNDATA,
    flags: u32,
) -> HRESULT;

type ResetExFn = unsafe extern "system" fn(
    this: *mut c_void,
    params: *mut D3DPRESENT_PARAMETERS,
    fullscreen_mode: *mut D3DDISPLAYMODEEX,
) -> HRESULT;

type ScPresentFn = unsafe extern "system" fn(
    this: *mut c_void,
    src_rect: *const RECT,
    dst_rect: *const RECT,
    dst_wnd: HWND,
    dirty_rgn: *const RGNDATA,
    flags: u32,
) -> HRESULT;

unsafe extern "system" fn hook_present(
    this: *mut c_void,
    src_rect: *const RECT,
    dst_rect: *const RECT,
    dst_wnd: HWND,
    dirty_rgn: *const RGNDATA,
) -> HRESULT {
    PRESENT_HITS.fetch_add(1, Ordering::Relaxed);
    let orig: PresentFn = std::mem::transmute(ORIG_PRESENT.load(Ordering::Acquire));

    let reentrant = IN_HOOK.with(|c| {
        let was = c.get();
        c.set(true);
        was
    });

    if !reentrant && !this.is_null() {
        let dev: IDirect3DDevice9 = Interface::from_raw(this);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            render_overlay(&dev);
        }));
        std::mem::forget(dev);
    }

    IN_HOOK.with(|c| c.set(reentrant));
    orig(this, src_rect, dst_rect, dst_wnd, dirty_rgn)
}

unsafe extern "system" fn hook_reset(
    this: *mut c_void,
    params: *mut D3DPRESENT_PARAMETERS,
) -> HRESULT {
    if let Ok(mut res) = resources().lock() {
        res.release_default_pool();
    }
    let orig: ResetFn = std::mem::transmute(ORIG_RESET.load(Ordering::Acquire));
    orig(this, params)
}

unsafe extern "system" fn hook_present_ex(
    this: *mut c_void,
    src_rect: *const RECT,
    dst_rect: *const RECT,
    dst_wnd: HWND,
    dirty_rgn: *const RGNDATA,
    flags: u32,
) -> HRESULT {
    PRESENT_EX_HITS.fetch_add(1, Ordering::Relaxed);
    let orig: PresentExFn = std::mem::transmute(ORIG_PRESENT_EX.load(Ordering::Acquire));

    let reentrant = IN_HOOK.with(|c| {
        let was = c.get();
        c.set(true);
        was
    });

    if !reentrant && !this.is_null() {
        let dev: IDirect3DDevice9 = Interface::from_raw(this);
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            render_overlay(&dev);
        }));
        std::mem::forget(dev);
    }

    IN_HOOK.with(|c| c.set(reentrant));
    orig(this, src_rect, dst_rect, dst_wnd, dirty_rgn, flags)
}

unsafe extern "system" fn hook_reset_ex(
    this: *mut c_void,
    params: *mut D3DPRESENT_PARAMETERS,
    fullscreen_mode: *mut D3DDISPLAYMODEEX,
) -> HRESULT {
    if let Ok(mut res) = resources().lock() {
        res.release_default_pool();
    }
    let orig: ResetExFn = std::mem::transmute(ORIG_RESET_EX.load(Ordering::Acquire));
    orig(this, params, fullscreen_mode)
}

unsafe extern "system" fn hook_swapchain_present(
    this: *mut c_void,
    src_rect: *const RECT,
    dst_rect: *const RECT,
    dst_wnd: HWND,
    dirty_rgn: *const RGNDATA,
    flags: u32,
) -> HRESULT {
    SWAPCHAIN_HITS.fetch_add(1, Ordering::Relaxed);
    let orig: ScPresentFn = std::mem::transmute(ORIG_SC_PRESENT.load(Ordering::Acquire));

    let reentrant = IN_HOOK.with(|c| {
        let was = c.get();
        c.set(true);
        was
    });

    if !reentrant && !this.is_null() {
        let sc: IDirect3DSwapChain9 = Interface::from_raw(this);
        if let Ok(dev) = sc.GetDevice() {
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                render_overlay(&dev);
            }));
        }
        std::mem::forget(sc);
    }

    IN_HOOK.with(|c| c.set(reentrant));
    orig(this, src_rect, dst_rect, dst_wnd, dirty_rgn, flags)
}

unsafe extern "system" fn hook_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let orig_ptr = ORIG_WNDPROC.load(Ordering::Acquire);
    let focused = FOCUS_ACTIVE.load(Ordering::Acquire);

    if focused {
        let x = (lparam.0 & 0xFFFF) as i16 as f32;
        let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
        let mut consume = false;

        match msg {
            WM_MOUSEMOVE => {
                if let Ok(mut q) = input_queue().lock() {
                    q.push(RawInputEvent::MouseMove { x, y });
                }
            }
            WM_LBUTTONDOWN => {
                if let Ok(mut q) = input_queue().lock() {
                    q.push(RawInputEvent::MouseDown { button: 0, x, y });
                }
                consume = true;
            }
            WM_LBUTTONUP => {
                if let Ok(mut q) = input_queue().lock() {
                    q.push(RawInputEvent::MouseUp { button: 0, x, y });
                }
                consume = true;
            }
            WM_RBUTTONDOWN => {
                if let Ok(mut q) = input_queue().lock() {
                    q.push(RawInputEvent::MouseDown { button: 1, x, y });
                }
                consume = true;
            }
            WM_RBUTTONUP => {
                if let Ok(mut q) = input_queue().lock() {
                    q.push(RawInputEvent::MouseUp { button: 1, x, y });
                }
                consume = true;
            }
            WM_MOUSEWHEEL => {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as f32 / 120.0;
                if let Ok(mut q) = input_queue().lock() {
                    q.push(RawInputEvent::Wheel { delta, x, y });
                }
                consume = true;
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let vk = wparam.0 as u32;
                let alt_down = (lparam.0 & (1 << 29)) != 0;
                if !(alt_down && (vk == 0x09 || vk == 0x73)) && vk != 0x7B && vk != 0xC0 {
                    let repeat = (lparam.0 & (1 << 30)) != 0;
                    if let Ok(mut q) = input_queue().lock() {
                        q.push(RawInputEvent::KeyDown { vk, repeat });
                    }
                    if msg == WM_KEYDOWN {
                        consume = true;
                    }
                }
            }
            WM_KEYUP | WM_SYSKEYUP => {
                let vk = wparam.0 as u32;
                if let Ok(mut q) = input_queue().lock() {
                    q.push(RawInputEvent::KeyUp { vk });
                }
            }
            WM_CHAR => {
                let unit = (wparam.0 & 0xFFFF) as u16;
                if (0xD800..=0xDBFF).contains(&unit) {
                    PENDING_HIGH_SURROGATE.store(unit, Ordering::Relaxed);
                } else if (0xDC00..=0xDFFF).contains(&unit) {
                    let hi = PENDING_HIGH_SURROGATE.swap(0, Ordering::Relaxed);
                    if hi != 0 {
                        let cp = 0x10000
                            + (((hi - 0xD800) as u32) << 10)
                            + ((unit - 0xDC00) as u32);
                        if let Some(ch) = char::from_u32(cp) {
                            if let Ok(mut q) = input_queue().lock() {
                                q.push(RawInputEvent::Char { ch });
                            }
                        }
                    }
                } else if let Some(ch) = char::from_u32(unit as u32) {
                    if let Ok(mut q) = input_queue().lock() {
                        q.push(RawInputEvent::Char { ch });
                    }
                }
                consume = true;
            }
            _ => {}
        }

        if consume {
            return LRESULT(0);
        }
    }

    if orig_ptr != 0 {
        let orig: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT =
            std::mem::transmute(orig_ptr);
        CallWindowProcW(Some(orig), hwnd, msg, wparam, lparam)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

unsafe fn install_wndproc(hwnd: HWND) {
    if GAME_HWND
        .compare_exchange(0, hwnd.0 as isize, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        let prev = SetWindowLongPtrW(hwnd, GWLP_WNDPROC, hook_wndproc as *const () as isize);
        ORIG_WNDPROC.store(prev, Ordering::Release);
    }
}

unsafe fn add_detour(
    seen: &mut HashSet<usize>,
    target: *mut c_void,
    detour: *mut c_void,
    store: &AtomicPtr<c_void>,
    tag: &str,
    diag: &mut String,
) -> bool {
    let addr = target as usize;
    if target.is_null() || !seen.insert(addr) {
        return false;
    }
    match MinHook::create_hook(target, detour) {
        Ok(orig) => {
            store.store(orig, Ordering::Release);
            match MinHook::enable_hook(target) {
                Ok(_) => {
                    diag.push_str(&format!("{tag}=ok@{addr:#x} "));
                    true
                }
                Err(e) => {
                    diag.push_str(&format!("{tag}=en_err:{e:?} "));
                    false
                }
            }
        }
        Err(e) => {
            diag.push_str(&format!("{tag}=cr_err:{e:?} "));
            false
        }
    }
}

pub fn install_hooks() -> bool {
    if HOOK_INSTALLED.load(Ordering::Acquire) {
        return true;
    }
    unsafe {
        let class_name: Vec<u16> = "STATIC\0".encode_utf16().collect();
        let hinst = GetModuleHandleW(None).ok();
        let hwnd = match CreateWindowExW(
            Default::default(),
            windows::core::PCWSTR(class_name.as_ptr()),
            windows::core::PCWSTR(class_name.as_ptr()),
            WS_POPUP,
            0,
            0,
            64,
            64,
            None,
            None,
            hinst.map(|m| m.into()),
            None,
        ) {
            Ok(h) => h,
            Err(e) => {
                set_error(format!("CreateWindowExW failed: {:?}", e));
                return false;
            }
        };

        let hwnd_valve = {
            extern "system" {
                fn FindWindowW(cls: *const u16, title: *const u16) -> HWND;
            }
            let cls: Vec<u16> = "Valve001\0".encode_utf16().collect();
            FindWindowW(cls.as_ptr(), ptr::null())
        };
        let target_hwnd = if !hwnd_valve.0.is_null() {
            hwnd_valve
        } else {
            hwnd
        };

        const NOWINDOWCHANGES: u32 = 0x0000_0800;
        const SW_VP: u32 = 0x0000_0020;
        const HW_VP: u32 = 0x0000_0040;

        let mut dev: Option<IDirect3DDevice9> = None;
        let mut is_ex = false;
        let mut diag = String::new();

        if let Ok(d3d_ex) = Direct3DCreate9Ex(D3D_SDK_VERSION) {
            let mut pp = D3DPRESENT_PARAMETERS {
                BackBufferWidth: 1,
                BackBufferHeight: 1,
                BackBufferFormat: D3DFMT_UNKNOWN,
                BackBufferCount: 1,
                SwapEffect: D3DSWAPEFFECT_DISCARD,
                hDeviceWindow: target_hwnd,
                Windowed: true.into(),
                ..Default::default()
            };
            let mut dev_ex: Option<IDirect3DDevice9Ex> = None;
            let mut hr: HRESULT = d3d_ex
                .CreateDeviceEx(
                    D3DADAPTER_DEFAULT,
                    D3DDEVTYPE_HAL,
                    target_hwnd,
                    HW_VP | NOWINDOWCHANGES,
                    &mut pp,
                    ptr::null_mut(),
                    &mut dev_ex,
                )
                .into();
            if hr.is_err() {
                hr = d3d_ex
                    .CreateDeviceEx(
                        D3DADAPTER_DEFAULT,
                        D3DDEVTYPE_HAL,
                        target_hwnd,
                        SW_VP | NOWINDOWCHANGES,
                        &mut pp,
                        ptr::null_mut(),
                        &mut dev_ex,
                    )
                    .into();
            }
            if hr.is_ok() {
                if let Some(dx) = dev_ex {
                    is_ex = true;
                    dev = dx.cast::<IDirect3DDevice9>().ok();
                }
            } else {
                diag.push_str(&format!("ex={:#x} ", hr.0 as u32));
            }
        }

        if dev.is_none() {
            if let Some(d3d) = Direct3DCreate9(D3D_SDK_VERSION) {
                let mut pp = D3DPRESENT_PARAMETERS {
                    BackBufferWidth: 1,
                    BackBufferHeight: 1,
                    BackBufferFormat: D3DFMT_UNKNOWN,
                    BackBufferCount: 1,
                    SwapEffect: D3DSWAPEFFECT_DISCARD,
                    hDeviceWindow: target_hwnd,
                    Windowed: true.into(),
                    ..Default::default()
                };
                let _ = d3d.CreateDevice(
                    D3DADAPTER_DEFAULT,
                    D3DDEVTYPE_HAL,
                    target_hwnd,
                    HW_VP | NOWINDOWCHANGES,
                    &mut pp,
                    &mut dev,
                );
            }
        }

        let Some(d) = dev else {
            let _ = DestroyWindow(hwnd);
            set_error(format!("No dummy device ({diag})"));
            return false;
        };

        let raw = d.as_raw() as *const *const *mut c_void;
        let vtable = *raw;
        let base_slots = std::mem::size_of::<IDirect3DDevice9_Vtbl>() / std::mem::size_of::<usize>();

        let fn_reset = *vtable.add(16);
        let fn_present = *vtable.add(17);
        let fn_present_ex = if is_ex {
            *vtable.add(base_slots + 2)
        } else {
            ptr::null_mut()
        };
        let fn_reset_ex = if is_ex {
            *vtable.add(base_slots + 13)
        } else {
            ptr::null_mut()
        };
        let fn_sc_present = if let Ok(sc) = d.GetSwapChain(0) {
            let sc_raw = sc.as_raw() as *const *const *mut c_void;
            *(*sc_raw).add(3)
        } else {
            ptr::null_mut()
        };

        // Release dummy device before enabling hooks
        drop(d);
        let _ = DestroyWindow(hwnd);

        let mut seen = HashSet::new();
        let mut count = 0;
        if add_detour(&mut seen, fn_reset, hook_reset as *const () as *mut c_void, &ORIG_RESET, "reset", &mut diag) {
            count += 1;
        }
        if add_detour(&mut seen, fn_present, hook_present as *const () as *mut c_void, &ORIG_PRESENT, "present", &mut diag) {
            count += 1;
        }
        if add_detour(&mut seen, fn_present_ex, hook_present_ex as *const () as *mut c_void, &ORIG_PRESENT_EX, "presentEx", &mut diag) {
            count += 1;
        }
        if add_detour(&mut seen, fn_reset_ex, hook_reset_ex as *const () as *mut c_void, &ORIG_RESET_EX, "resetEx", &mut diag) {
            count += 1;
        }
        if add_detour(&mut seen, fn_sc_present, hook_swapchain_present as *const () as *mut c_void, &ORIG_SC_PRESENT, "scPresent", &mut diag) {
            count += 1;
        }

        if count > 0 {
            HOOK_INSTALLED.store(true, Ordering::Release);
            set_error(format!("ok ({count}) {diag}"));
            true
        } else {
            set_error(format!("no detours installed {diag}"));
            false
        }
    }
}

pub fn uninstall_hooks() {
    if !HOOK_INSTALLED.swap(false, Ordering::AcqRel) {
        return;
    }
    unsafe {
        let _ = MinHook::disable_all_hooks();
        let hwnd = GAME_HWND.swap(0, Ordering::AcqRel);
        let orig_wp = ORIG_WNDPROC.swap(0, Ordering::AcqRel);
        if hwnd != 0 && orig_wp != 0 {
            SetWindowLongPtrW(HWND(hwnd as *mut c_void), GWLP_WNDPROC, orig_wp);
        }
        if let Ok(mut res) = resources().lock() {
            res.release_all();
        }
    }
}
