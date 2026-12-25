#![cfg(target_os = "linux")]

//! Linux Native OpenGL backend scaffold for `gmcl_siliconui_linux64.so`.
//! On Linux Proton, GMod runs the Windows build and uses `backend_dx9.rs` via DXVK automatically.
//! On Native Linux, this backend targets `SDL_GL_SwapWindow` / `glXSwapBuffers` + `kawase_gl.glsl`.

use siliconui_core::BackdropBlurRegion;
use std::sync::{Mutex, OnceLock};

#[derive(Default)]
pub struct SharedRenderState {
    pub width: u32,
    pub height: u32,
    pub pixels_rgba: Vec<u8>,
    pub blur_regions: Vec<BackdropBlurRegion>,
    pub generation: u64,
    pub visible: bool,
}

static SHARED: OnceLock<Mutex<SharedRenderState>> = OnceLock::new();

pub fn shared() -> &'static Mutex<SharedRenderState> {
    SHARED.get_or_init(|| Mutex::new(SharedRenderState::default()))
}

pub fn install_hooks() -> bool {
    // TODO: hook SDL_GL_SwapWindow via dlsym(RTLD_NEXT) when native Linux client testing is available.
    false
}

pub fn uninstall_hooks() {}
