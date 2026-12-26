#![allow(non_snake_case)]
//! Linux OpenGL/EGL `LD_PRELOAD` overlay (`libsteamoxide_gl_overlay.so`) for SteamOxide.
//!
//! Intercepts `eglSwapBuffers*` (Wine/Proton `WINE_USE_EGL=1`, native Wayland EGL)
//! and `glXSwapBuffers` (X11/XWayland OpenGL) via direct exports and `dlsym`
//! interposition, and reuses `vk_overlay::{net, input, wire}` for loopback IPC,
//! X11/XWayland input, and Proton-Wineland's Wayland external-input ABI.

#[cfg(target_os = "linux")]
pub use VkLayer_steamoxide_overlay::wire;

#[cfg(target_os = "linux")]
#[allow(dead_code)]
#[path = "../../steamclient/src/overlay/util.rs"]
mod util;

#[cfg(target_os = "linux")]
mod linux {
    use super::util;
    use VkLayer_steamoxide_overlay::input::{self, SurfaceKind};
    use VkLayer_steamoxide_overlay::net::{self, Frame, TexOp};
    use VkLayer_steamoxide_overlay::wire::{FromGame, TexSet, VERTEX_SIZE};
    use std::cell::Cell;
    use std::collections::{HashMap, HashSet};
    use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_ulong, c_void};
    use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
    use std::sync::{LazyLock, Mutex, OnceLock};
    use std::time::Instant;

    const RTLD_DEFAULT: *mut c_void = std::ptr::null_mut();
    const RTLD_NEXT: *mut c_void = -1isize as *mut c_void;
    const RTLD_NOW: c_int = 2;
    const RTLD_NOLOAD: c_int = 4;

    const EGL_HEIGHT: c_int = 0x3056;
    const EGL_WIDTH: c_int = 0x3057;

    unsafe extern "C" {
        fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
        fn dlvsym(
            handle: *mut c_void,
            symbol: *const c_char,
            version: *const c_char,
        ) -> *mut c_void;
    }

    type DlsymFn = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
    type FilterSymFn = unsafe extern "C" fn(*const c_char, *mut c_void) -> *mut c_void;

    type EglSwapBuffersFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
    type EglSwapBuffersWithDamageFn =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_int, c_int) -> c_uint;
    type EglGetProcAddressFn = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    type EglDestroyContextFn = unsafe extern "C" fn(*mut c_void, *mut c_void) -> c_uint;
    type EglGetCurrentContextFn = unsafe extern "C" fn() -> *mut c_void;
    type EglQuerySurfaceFn =
        unsafe extern "C" fn(*mut c_void, *mut c_void, c_int, *mut c_int) -> c_uint;

    type GlxSwapBuffersFn = unsafe extern "C" fn(*mut c_void, c_ulong);
    type GlxDestroyContextFn = unsafe extern "C" fn(*mut c_void, *mut c_void);
    type GlxGetCurrentContextFn = unsafe extern "C" fn() -> *mut c_void;
    type GlxGetProcAddressFn = unsafe extern "C" fn(*const u8) -> *mut c_void;

    static REAL_DLSYM: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static HTML_SHIM_FILTER: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

    static REAL_EGL_SWAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static REAL_EGL_SWAP_DMG_KHR: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static REAL_EGL_SWAP_DMG_EXT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static REAL_EGL_GET_PROC: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static REAL_EGL_DESTROY_CTX: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static REAL_GLX_SWAP: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
    static REAL_GLX_DESTROY_CTX: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

    fn real_dlsym() -> Option<DlsymFn> {
        let mut p = REAL_DLSYM.load(Ordering::Acquire);
        if p.is_null() {
            for ver in [c"GLIBC_2.2.5", c"GLIBC_2.17", c"GLIBC_2.34"] {
                p = unsafe { dlvsym(RTLD_NEXT, c"dlsym".as_ptr(), ver.as_ptr()) };
                if !p.is_null() {
                    REAL_DLSYM.store(p, Ordering::Release);
                    break;
                }
            }
        }
        if p.is_null() {
            None
        } else {
            Some(unsafe { std::mem::transmute::<*mut c_void, DlsymFn>(p) })
        }
    }

    fn resolve_next(slot: &AtomicPtr<c_void>, name: &CStr, self_ptr: *mut c_void) -> *mut c_void {
        let p = slot.load(Ordering::Acquire);
        if !p.is_null() && p != self_ptr {
            return p;
        }
        let Some(next) = real_dlsym() else {
            return std::ptr::null_mut();
        };
        let resolved = unsafe { next(RTLD_NEXT, name.as_ptr()) };
        if !resolved.is_null() && resolved != self_ptr {
            slot.store(resolved, Ordering::Release);
            return resolved;
        }
        std::ptr::null_mut()
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn steamoxide_gl_overlay_filter_sym(
        symbol: *const c_char,
        res: *mut c_void,
    ) -> *mut c_void {
        if !net::is_enabled() || res.is_null() || symbol.is_null() {
            return res;
        }
        let name = unsafe { CStr::from_ptr(symbol) }.to_bytes();
        let hook_for = |slot: &AtomicPtr<c_void>, hook: *mut c_void| -> *mut c_void {
            if res != hook {
                slot.store(res, Ordering::Release);
            }
            hook
        };
        match name {
            b"eglSwapBuffers" => hook_for(&REAL_EGL_SWAP, eglSwapBuffers as *mut c_void),
            b"eglSwapBuffersWithDamageKHR" => hook_for(
                &REAL_EGL_SWAP_DMG_KHR,
                eglSwapBuffersWithDamageKHR as *mut c_void,
            ),
            b"eglSwapBuffersWithDamageEXT" => hook_for(
                &REAL_EGL_SWAP_DMG_EXT,
                eglSwapBuffersWithDamageEXT as *mut c_void,
            ),
            b"eglGetProcAddress" => hook_for(&REAL_EGL_GET_PROC, eglGetProcAddress as *mut c_void),
            b"eglDestroyContext" => {
                hook_for(&REAL_EGL_DESTROY_CTX, eglDestroyContext as *mut c_void)
            }
            b"glXSwapBuffers" => hook_for(&REAL_GLX_SWAP, glXSwapBuffers as *mut c_void),
            b"glXDestroyContext" => {
                hook_for(&REAL_GLX_DESTROY_CTX, glXDestroyContext as *mut c_void)
            }
            _ => res,
        }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void {
        let Some(next) = real_dlsym() else {
            return std::ptr::null_mut();
        };
        let res = unsafe { next(handle, symbol) };
        if res.is_null() || symbol.is_null() {
            return res;
        }
        let out = unsafe { steamoxide_gl_overlay_filter_sym(symbol, res) };
        if out != res {
            return out;
        }
        let mut html_filter = HTML_SHIM_FILTER.load(Ordering::Acquire);
        if html_filter.is_null() {
            html_filter = unsafe { next(RTLD_DEFAULT, c"steamoxide_html_shim_filter_sym".as_ptr()) };
            if !html_filter.is_null() {
                HTML_SHIM_FILTER.store(html_filter, Ordering::Release);
            }
        }
        if !html_filter.is_null() {
            let filter: FilterSymFn =
                unsafe { std::mem::transmute::<*mut c_void, FilterSymFn>(html_filter) };
            return unsafe { filter(symbol, res) };
        }
        res
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn eglGetProcAddress(procname: *const c_char) -> *mut c_void {
        let real_ptr = resolve_next(
            &REAL_EGL_GET_PROC,
            c"eglGetProcAddress",
            eglGetProcAddress as *mut c_void,
        );
        if real_ptr.is_null() {
            return std::ptr::null_mut();
        }
        let real: EglGetProcAddressFn = unsafe { std::mem::transmute(real_ptr) };
        let res = unsafe { real(procname) };
        unsafe { steamoxide_gl_overlay_filter_sym(procname, res) }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn eglSwapBuffers(dpy: *mut c_void, surface: *mut c_void) -> c_uint {
        on_egl_swap(dpy, surface);
        let real_ptr = resolve_next(
            &REAL_EGL_SWAP,
            c"eglSwapBuffers",
            eglSwapBuffers as *mut c_void,
        );
        if real_ptr.is_null() {
            return 0;
        }
        let real: EglSwapBuffersFn = unsafe { std::mem::transmute(real_ptr) };
        unsafe { real(dpy, surface) }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn eglSwapBuffersWithDamageKHR(
        dpy: *mut c_void,
        surface: *mut c_void,
        rects: *const c_int,
        n_rects: c_int,
    ) -> c_uint {
        on_egl_swap(dpy, surface);
        let real_ptr = resolve_next(
            &REAL_EGL_SWAP_DMG_KHR,
            c"eglSwapBuffersWithDamageKHR",
            eglSwapBuffersWithDamageKHR as *mut c_void,
        );
        if real_ptr.is_null() {
            return unsafe { eglSwapBuffers(dpy, surface) };
        }
        let real: EglSwapBuffersWithDamageFn = unsafe { std::mem::transmute(real_ptr) };
        unsafe { real(dpy, surface, rects, n_rects) }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn eglSwapBuffersWithDamageEXT(
        dpy: *mut c_void,
        surface: *mut c_void,
        rects: *const c_int,
        n_rects: c_int,
    ) -> c_uint {
        on_egl_swap(dpy, surface);
        let real_ptr = resolve_next(
            &REAL_EGL_SWAP_DMG_EXT,
            c"eglSwapBuffersWithDamageEXT",
            eglSwapBuffersWithDamageEXT as *mut c_void,
        );
        if real_ptr.is_null() {
            return unsafe { eglSwapBuffers(dpy, surface) };
        }
        let real: EglSwapBuffersWithDamageFn = unsafe { std::mem::transmute(real_ptr) };
        unsafe { real(dpy, surface, rects, n_rects) }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn eglDestroyContext(dpy: *mut c_void, ctx: *mut c_void) -> c_uint {
        drop_context(ctx as usize);
        let real_ptr = resolve_next(
            &REAL_EGL_DESTROY_CTX,
            c"eglDestroyContext",
            eglDestroyContext as *mut c_void,
        );
        if real_ptr.is_null() {
            return 0;
        }
        let real: EglDestroyContextFn = unsafe { std::mem::transmute(real_ptr) };
        unsafe { real(dpy, ctx) }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn glXSwapBuffers(dpy: *mut c_void, drawable: c_ulong) {
        on_glx_swap(drawable);
        let real_ptr = resolve_next(
            &REAL_GLX_SWAP,
            c"glXSwapBuffers",
            glXSwapBuffers as *mut c_void,
        );
        if !real_ptr.is_null() {
            let real: GlxSwapBuffersFn = unsafe { std::mem::transmute(real_ptr) };
            unsafe { real(dpy, drawable) };
        }
    }

    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn glXDestroyContext(dpy: *mut c_void, ctx: *mut c_void) {
        drop_context(ctx as usize);
        let real_ptr = resolve_next(
            &REAL_GLX_DESTROY_CTX,
            c"glXDestroyContext",
            glXDestroyContext as *mut c_void,
        );
        if !real_ptr.is_null() {
            let real: GlxDestroyContextFn = unsafe { std::mem::transmute(real_ptr) };
            unsafe { real(dpy, ctx) };
        }
    }

    // ---- EGL / GLX runtime helpers -----------------------------------------

    struct EglProcs {
        get_current_context: EglGetCurrentContextFn,
        query_surface: EglQuerySurfaceFn,
        get_proc_address: Option<EglGetProcAddressFn>,
    }

    struct GlxProcs {
        get_current_context: GlxGetCurrentContextFn,
        get_proc_address: Option<GlxGetProcAddressFn>,
    }

    fn sym_from_libs(libs: &[&CStr], name: &CStr) -> *mut c_void {
        let Some(next) = real_dlsym() else {
            return std::ptr::null_mut();
        };
        for lib in libs {
            let h = unsafe { dlopen(lib.as_ptr(), RTLD_NOW | RTLD_NOLOAD) };
            if !h.is_null() {
                let p = unsafe { next(h, name.as_ptr()) };
                if !p.is_null() {
                    return p;
                }
            }
        }
        unsafe { next(RTLD_DEFAULT, name.as_ptr()) }
    }

    fn egl_procs() -> Option<&'static EglProcs> {
        static EGL: OnceLock<Option<EglProcs>> = OnceLock::new();
        EGL.get_or_init(|| {
            let libs = [c"libEGL.so.1", c"libEGL.so"];
            let get_ctx = sym_from_libs(&libs, c"eglGetCurrentContext");
            let query_surf = sym_from_libs(&libs, c"eglQuerySurface");
            if get_ctx.is_null() || query_surf.is_null() {
                return None;
            }
            let raw_gpa = resolve_next(
                &REAL_EGL_GET_PROC,
                c"eglGetProcAddress",
                eglGetProcAddress as *mut c_void,
            );
            let gpa = if !raw_gpa.is_null() {
                Some(unsafe { std::mem::transmute::<*mut c_void, EglGetProcAddressFn>(raw_gpa) })
            } else {
                let p = sym_from_libs(&libs, c"eglGetProcAddress");
                (!p.is_null() && p != eglGetProcAddress as *mut c_void)
                    .then(|| unsafe { std::mem::transmute::<*mut c_void, EglGetProcAddressFn>(p) })
            };
            Some(EglProcs {
                get_current_context: unsafe {
                    std::mem::transmute::<*mut c_void, EglGetCurrentContextFn>(get_ctx)
                },
                query_surface: unsafe {
                    std::mem::transmute::<*mut c_void, EglQuerySurfaceFn>(query_surf)
                },
                get_proc_address: gpa,
            })
        })
        .as_ref()
    }

    fn glx_procs() -> Option<&'static GlxProcs> {
        static GLX: OnceLock<Option<GlxProcs>> = OnceLock::new();
        GLX.get_or_init(|| {
            let libs = [c"libGLX.so.0", c"libGL.so.1", c"libGL.so"];
            let get_ctx = sym_from_libs(&libs, c"glXGetCurrentContext");
            if get_ctx.is_null() {
                return None;
            }
            let gpa = [c"glXGetProcAddressARB", c"glXGetProcAddress"]
                .iter()
                .map(|n| sym_from_libs(&libs, n))
                .find(|p| !p.is_null())
                .map(|p| unsafe { std::mem::transmute::<*mut c_void, GlxGetProcAddressFn>(p) });
            Some(GlxProcs {
                get_current_context: unsafe {
                    std::mem::transmute::<*mut c_void, GlxGetCurrentContextFn>(get_ctx)
                },
                get_proc_address: gpa,
            })
        })
        .as_ref()
    }

    fn resolve_gl_sym(
        proc_name: &str,
        egl_gpa: Option<EglGetProcAddressFn>,
        glx_gpa: Option<GlxGetProcAddressFn>,
    ) -> Option<*mut c_void> {
        let cname = CString::new(proc_name).ok()?;
        if let Some(f) = egl_gpa {
            let p = unsafe { f(cname.as_ptr()) };
            if !p.is_null() {
                return Some(p);
            }
        }
        if let Some(f) = glx_gpa {
            let p = unsafe { f(cname.as_ptr().cast()) };
            if !p.is_null() {
                return Some(p);
            }
        }
        let p = sym_from_libs(
            &[
                c"libOpenGL.so.0",
                c"libGL.so.1",
                c"libGLESv2.so.2",
                c"libEGL.so.1",
            ],
            &cname,
        );
        (!p.is_null()).then_some(p)
    }

    // ---- Present / Swap interception ---------------------------------------

    thread_local! {
        static IN_SWAP: Cell<bool> = const { Cell::new(false) };
    }

    struct FpsTracker {
        frames: u32,
        since: Instant,
    }

    #[derive(Default)]
    struct Renderers {
        contexts: HashMap<usize, GlRenderer>,
        textures: HashMap<u64, TexSet>,
    }

    static RENDERERS: LazyLock<Mutex<Renderers>> = LazyLock::new(Mutex::default);
    static FPS: LazyLock<Mutex<Option<FpsTracker>>> = LazyLock::new(|| Mutex::new(None));
    static LAST_FPS: AtomicU32 = AtomicU32::new(0);

    fn drop_context(key: usize) {
        if let Ok(mut g) = RENDERERS.lock() {
            g.contexts.remove(&key);
        }
    }

    fn on_egl_swap(dpy: *mut c_void, surface: *mut c_void) {
        if !net::is_enabled() || dpy.is_null() || surface.is_null() {
            return;
        }
        if IN_SWAP.with(|f| f.replace(true)) {
            return;
        }
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(egl) = egl_procs() else { return };
            let ctx = unsafe { (egl.get_current_context)() };
            if ctx.is_null() {
                return;
            }
            let (mut w, mut h) = (0 as c_int, 0 as c_int);
            if unsafe { (egl.query_surface)(dpy, surface, EGL_WIDTH, &mut w) } == 0
                || unsafe { (egl.query_surface)(dpy, surface, EGL_HEIGHT, &mut h) } == 0
                || w < 128
                || h < 128
            {
                return;
            }
            let surface_kind = if std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty())
            {
                SurfaceKind::Wayland
            } else {
                SurfaceKind::X11(0)
            };
            on_present(ctx as usize, (w as u32, h as u32), surface_kind, |name| {
                resolve_gl_sym(name, egl.get_proc_address, None)
            });
        }));
        IN_SWAP.with(|f| f.set(false));
    }

    fn on_glx_swap(drawable: c_ulong) {
        if !net::is_enabled() || drawable == 0 {
            return;
        }
        if IN_SWAP.with(|f| f.replace(true)) {
            return;
        }
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let Some(glx) = glx_procs() else { return };
            let ctx = unsafe { (glx.get_current_context)() };
            if ctx.is_null() {
                return;
            }
            let Some(p_get_int) = resolve_gl_sym("glGetIntegerv", None, glx.get_proc_address)
            else {
                return;
            };
            let get_int: unsafe extern "C" fn(c_uint, *mut c_int) =
                unsafe { std::mem::transmute(p_get_int) };
            let mut vp = [0i32; 4];
            unsafe { get_int(GL_VIEWPORT, vp.as_mut_ptr()) };
            if vp[2] < 128 || vp[3] < 128 {
                return;
            }
            on_present(
                ctx as usize,
                (vp[2] as u32, vp[3] as u32),
                SurfaceKind::X11(drawable as u64),
                |name| resolve_gl_sym(name, None, glx.get_proc_address),
            );
        }));
        IN_SWAP.with(|f| f.set(false));
    }

    fn on_present(
        key: usize,
        size: (u32, u32),
        surface_kind: SurfaceKind,
        mut resolve_proc: impl FnMut(&str) -> Option<*mut c_void>,
    ) {
        input::set_surface(surface_kind);
        input::ensure_started();
        net::shared().update_size(size.0, size.1);
        input::sync_wine_thread();

        if let Ok(mut g) = FPS.lock() {
            let st = g.get_or_insert_with(|| FpsTracker {
                frames: 0,
                since: Instant::now(),
            });
            st.frames += 1;
            let elapsed = st.since.elapsed().as_secs_f32();
            if elapsed >= 1.0 {
                let fps = (st.frames as f32 / elapsed).round() as u32;
                LAST_FPS.store(fps, Ordering::Relaxed);
                net::shared().send(FromGame::Fps(fps));
                st.frames = 0;
                st.since = Instant::now();
            }
        }

        let take_shot = net::shared().take_screenshot_request();
        let frame = net::shared().current_frame();
        let mut tex_ops = net::shared().drain_tex_ops();
        if frame.is_none() && tex_ops.is_empty() && !take_shot {
            return;
        }

        let Ok(mut cache) = RENDERERS.lock() else {
            if take_shot {
                net::shared().send(FromGame::Screenshot(false));
            }
            return;
        };

        let mut seeded_new = false;
        if !cache.contexts.contains_key(&key) {
            if cache.contexts.len() >= 8 {
                if take_shot {
                    net::shared().send(FromGame::Screenshot(false));
                }
                return;
            }
            let Ok(mut renderer) = (unsafe { GlRenderer::new(key, size, &mut resolve_proc) })
            else {
                if take_shot {
                    net::shared().send(FromGame::Screenshot(false));
                }
                return;
            };
            renderer.dirty.extend(cache.textures.keys().copied());
            cache.contexts.insert(key, renderer);
            seeded_new = true;
        }

        if seeded_new {
            let mut seeded = net::shared().snapshot_tex_ops();
            seeded.append(&mut tex_ops);
            tex_ops = seeded;
        }

        let Renderers { contexts, textures } = &mut *cache;
        for op in tex_ops {
            match &op {
                TexOp::ClearAll => {
                    textures.clear();
                    for (&ctx_key, r) in contexts.iter_mut() {
                        if ctx_key == key {
                            unsafe { r.clear_all() };
                        } else {
                            r.clear_pending = true;
                            r.dirty.clear();
                        }
                    }
                }
                TexOp::Free(id) => {
                    textures.remove(id);
                    for (&ctx_key, r) in contexts.iter_mut() {
                        if ctx_key != key {
                            r.dirty.insert(*id);
                        }
                    }
                    if let Some(r) = contexts.get_mut(&key) {
                        if !r.dirty.contains(id) {
                            unsafe { r.apply(op) };
                        }
                    }
                }
                TexOp::Set(t) if util::validate_tex_rgba(t.size, t.rgba.len()).is_some() => {
                    let id = t.id;
                    for (&ctx_key, r) in contexts.iter_mut() {
                        if ctx_key != key {
                            r.dirty.insert(id);
                        }
                    }
                    if let Some([x, y]) = t.pos {
                        if let Some(full) = textures.get_mut(&id)
                            && util::validate_tex_subrect([x, y], t.size, full.size)
                        {
                            full.linear = t.linear;
                            for (row, bytes) in
                                t.rgba.chunks_exact(t.size[0] as usize * 4).enumerate()
                            {
                                let offset =
                                    ((y as usize + row) * full.size[0] as usize + x as usize) * 4;
                                full.rgba[offset..offset + bytes.len()].copy_from_slice(bytes);
                            }
                        }
                    } else {
                        textures.insert(id, t.clone());
                    }
                    if let Some(r) = contexts.get_mut(&key) {
                        if !r.dirty.contains(&id) {
                            unsafe { r.apply(op) };
                        }
                    }
                }
                _ => {}
            }
        }

        let Some(r) = contexts.get_mut(&key) else {
            if take_shot {
                net::shared().send(FromGame::Screenshot(false));
            }
            return;
        };
        r.size = size;
        if r.clear_pending {
            r.clear_pending = false;
            unsafe { r.clear_all() };
            r.dirty.extend(textures.keys().copied());
        }
        for id in std::mem::take(&mut r.dirty) {
            let op = textures
                .get(&id)
                .cloned()
                .map_or(TexOp::Free(id), TexOp::Set);
            unsafe { r.apply(op) };
        }
        if let Some(frame) = frame.filter(|f| !f.meshes.is_empty()) {
            unsafe { r.draw(&frame) };
        }
        if take_shot {
            match unsafe { r.read_screenshot_rgb() } {
                Some((w, h, rgb)) => net::shared().send_screenshot_rgb(w, h, rgb),
                None => net::shared().send(FromGame::Screenshot(false)),
            }
        }
    }

    // ---- GL constants & renderer -------------------------------------------

    const GL_FALSE: u8 = 0;
    const GL_TRIANGLES: c_uint = 0x0004;
    const GL_UNSIGNED_BYTE: c_uint = 0x1401;
    const GL_UNSIGNED_INT: c_uint = 0x1405;
    const GL_FLOAT: c_uint = 0x1406;
    const GL_RGBA: c_uint = 0x1908;
    const GL_NEAREST: c_int = 0x2600;
    const GL_LINEAR: c_int = 0x2601;
    const GL_TEXTURE_MAG_FILTER: c_uint = 0x2800;
    const GL_TEXTURE_MIN_FILTER: c_uint = 0x2801;
    const GL_TEXTURE_WRAP_S: c_uint = 0x2802;
    const GL_TEXTURE_WRAP_T: c_uint = 0x2803;
    const GL_CLAMP_TO_EDGE: c_int = 0x812F;
    const GL_TEXTURE_2D: c_uint = 0x0DE1;
    const GL_TEXTURE0: c_uint = 0x84C0;
    const GL_ACTIVE_TEXTURE: c_uint = 0x84E0;
    const GL_TEXTURE_BINDING_2D: c_uint = 0x8069;
    const GL_SAMPLER_BINDING: c_uint = 0x8919;
    const GL_BLEND: c_uint = 0x0BE2;
    const GL_ONE: c_uint = 1;
    const GL_ONE_MINUS_SRC_ALPHA: c_uint = 0x0303;
    const GL_ONE_MINUS_DST_ALPHA: c_uint = 0x0305;
    const GL_FUNC_ADD: c_uint = 0x8006;
    const GL_BLEND_SRC_RGB: c_uint = 0x80C9;
    const GL_BLEND_DST_RGB: c_uint = 0x80C8;
    const GL_BLEND_SRC_ALPHA: c_uint = 0x80CB;
    const GL_BLEND_DST_ALPHA: c_uint = 0x80CA;
    const GL_BLEND_EQUATION_RGB: c_uint = 0x8009;
    const GL_BLEND_EQUATION_ALPHA: c_uint = 0x883D;
    const GL_SCISSOR_TEST: c_uint = 0x0C11;
    const GL_SCISSOR_BOX: c_uint = 0x0C10;
    const GL_VIEWPORT: c_uint = 0x0BA2;
    const GL_DEPTH_TEST: c_uint = 0x0B71;
    const GL_STENCIL_TEST: c_uint = 0x0B90;
    const GL_CULL_FACE: c_uint = 0x0B44;
    const GL_FRAMEBUFFER_SRGB: c_uint = 0x8DB9;
    const GL_FRONT_AND_BACK: c_uint = 0x0408;
    const GL_FILL: c_uint = 0x1B02;
    const GL_POLYGON_MODE: c_uint = 0x0B40;
    const GL_PACK_ALIGNMENT: c_uint = 0x0D05;
    const GL_UNPACK_ROW_LENGTH: c_uint = 0x0CF2;
    const GL_UNPACK_SKIP_ROWS: c_uint = 0x0CF3;
    const GL_UNPACK_SKIP_PIXELS: c_uint = 0x0CF4;
    const GL_UNPACK_ALIGNMENT: c_uint = 0x0CF5;
    const GL_ARRAY_BUFFER: c_uint = 0x8892;
    const GL_ELEMENT_ARRAY_BUFFER: c_uint = 0x8893;
    const GL_ARRAY_BUFFER_BINDING: c_uint = 0x8894;
    const GL_ELEMENT_ARRAY_BUFFER_BINDING: c_uint = 0x8895;
    const GL_VERTEX_ARRAY_BINDING: c_uint = 0x85B5;
    const GL_CURRENT_PROGRAM: c_uint = 0x8B8D;
    const GL_DRAW_FRAMEBUFFER: c_uint = 0x8CA9;
    const GL_READ_FRAMEBUFFER: c_uint = 0x8CA8;
    const GL_DRAW_FRAMEBUFFER_BINDING: c_uint = 0x8CA6;
    const GL_READ_FRAMEBUFFER_BINDING: c_uint = 0x8CAA;
    const GL_STREAM_DRAW: c_uint = 0x88E0;
    const GL_FRAGMENT_SHADER: c_uint = 0x8B30;
    const GL_VERTEX_SHADER: c_uint = 0x8B31;
    const GL_COMPILE_STATUS: c_uint = 0x8B81;
    const GL_LINK_STATUS: c_uint = 0x8B82;

    struct GlFns {
        enable: unsafe extern "C" fn(c_uint),
        disable: unsafe extern "C" fn(c_uint),
        is_enabled: unsafe extern "C" fn(c_uint) -> u8,
        get_integerv: unsafe extern "C" fn(c_uint, *mut c_int),
        viewport: unsafe extern "C" fn(c_int, c_int, c_int, c_int),
        scissor: unsafe extern "C" fn(c_int, c_int, c_int, c_int),
        polygon_mode: Option<unsafe extern "C" fn(c_uint, c_uint)>,
        gen_textures: unsafe extern "C" fn(c_int, *mut c_uint),
        delete_textures: unsafe extern "C" fn(c_int, *const c_uint),
        bind_texture: unsafe extern "C" fn(c_uint, c_uint),
        tex_parameteri: unsafe extern "C" fn(c_uint, c_uint, c_int),
        tex_image_2d: unsafe extern "C" fn(
            c_uint,
            c_int,
            c_int,
            c_int,
            c_int,
            c_int,
            c_uint,
            c_uint,
            *const c_void,
        ),
        tex_sub_image_2d: unsafe extern "C" fn(
            c_uint,
            c_int,
            c_int,
            c_int,
            c_int,
            c_int,
            c_uint,
            c_uint,
            *const c_void,
        ),
        pixel_storei: unsafe extern "C" fn(c_uint, c_int),
        read_pixels: unsafe extern "C" fn(c_int, c_int, c_int, c_int, c_uint, c_uint, *mut c_void),
        draw_elements: unsafe extern "C" fn(c_uint, c_int, c_uint, *const c_void),
        active_texture: unsafe extern "C" fn(c_uint),
        blend_func_separate: unsafe extern "C" fn(c_uint, c_uint, c_uint, c_uint),
        blend_equation_separate: unsafe extern "C" fn(c_uint, c_uint),
        create_shader: unsafe extern "C" fn(c_uint) -> c_uint,
        shader_source: unsafe extern "C" fn(c_uint, c_int, *const *const c_char, *const c_int),
        compile_shader: unsafe extern "C" fn(c_uint),
        get_shaderiv: unsafe extern "C" fn(c_uint, c_uint, *mut c_int),
        delete_shader: unsafe extern "C" fn(c_uint),
        create_program: unsafe extern "C" fn() -> c_uint,
        attach_shader: unsafe extern "C" fn(c_uint, c_uint),
        link_program: unsafe extern "C" fn(c_uint),
        get_programiv: unsafe extern "C" fn(c_uint, c_uint, *mut c_int),
        use_program: unsafe extern "C" fn(c_uint),
        delete_program: unsafe extern "C" fn(c_uint),
        get_uniform_location: unsafe extern "C" fn(c_uint, *const c_char) -> c_int,
        get_attrib_location: unsafe extern "C" fn(c_uint, *const c_char) -> c_int,
        uniform1i: unsafe extern "C" fn(c_int, c_int),
        uniform2f: unsafe extern "C" fn(c_int, f32, f32),
        gen_buffers: unsafe extern "C" fn(c_int, *mut c_uint),
        delete_buffers: unsafe extern "C" fn(c_int, *const c_uint),
        bind_buffer: unsafe extern "C" fn(c_uint, c_uint),
        buffer_data: unsafe extern "C" fn(c_uint, isize, *const c_void, c_uint),
        enable_vertex_attrib_array: unsafe extern "C" fn(c_uint),
        vertex_attrib_pointer:
            unsafe extern "C" fn(c_uint, c_int, c_uint, u8, c_int, *const c_void),
        gen_vertex_arrays: Option<unsafe extern "C" fn(c_int, *mut c_uint)>,
        delete_vertex_arrays: Option<unsafe extern "C" fn(c_int, *const c_uint)>,
        bind_vertex_array: Option<unsafe extern "C" fn(c_uint)>,
        bind_framebuffer: Option<unsafe extern "C" fn(c_uint, c_uint)>,
        bind_sampler: Option<unsafe extern "C" fn(c_uint, c_uint)>,
    }

    macro_rules! load_gl {
        ($resolve:ident, $name:literal) => {
            std::mem::transmute(
                $resolve($name).ok_or_else(|| format!("missing GL proc {}", $name))?,
            )
        };
    }

    macro_rules! load_gl_opt {
        ($resolve:ident, $name:literal) => {
            $resolve($name).map(|p| std::mem::transmute(p))
        };
    }

    impl GlFns {
        unsafe fn load(
            resolve: &mut impl FnMut(&str) -> Option<*mut c_void>,
        ) -> Result<Self, String> {
            unsafe {
                Ok(Self {
                    enable: load_gl!(resolve, "glEnable"),
                    disable: load_gl!(resolve, "glDisable"),
                    is_enabled: load_gl!(resolve, "glIsEnabled"),
                    get_integerv: load_gl!(resolve, "glGetIntegerv"),
                    viewport: load_gl!(resolve, "glViewport"),
                    scissor: load_gl!(resolve, "glScissor"),
                    polygon_mode: load_gl_opt!(resolve, "glPolygonMode"),
                    gen_textures: load_gl!(resolve, "glGenTextures"),
                    delete_textures: load_gl!(resolve, "glDeleteTextures"),
                    bind_texture: load_gl!(resolve, "glBindTexture"),
                    tex_parameteri: load_gl!(resolve, "glTexParameteri"),
                    tex_image_2d: load_gl!(resolve, "glTexImage2D"),
                    tex_sub_image_2d: load_gl!(resolve, "glTexSubImage2D"),
                    pixel_storei: load_gl!(resolve, "glPixelStorei"),
                    read_pixels: load_gl!(resolve, "glReadPixels"),
                    draw_elements: load_gl!(resolve, "glDrawElements"),
                    active_texture: load_gl!(resolve, "glActiveTexture"),
                    blend_func_separate: load_gl!(resolve, "glBlendFuncSeparate"),
                    blend_equation_separate: load_gl!(resolve, "glBlendEquationSeparate"),
                    create_shader: load_gl!(resolve, "glCreateShader"),
                    shader_source: load_gl!(resolve, "glShaderSource"),
                    compile_shader: load_gl!(resolve, "glCompileShader"),
                    get_shaderiv: load_gl!(resolve, "glGetShaderiv"),
                    delete_shader: load_gl!(resolve, "glDeleteShader"),
                    create_program: load_gl!(resolve, "glCreateProgram"),
                    attach_shader: load_gl!(resolve, "glAttachShader"),
                    link_program: load_gl!(resolve, "glLinkProgram"),
                    get_programiv: load_gl!(resolve, "glGetProgramiv"),
                    use_program: load_gl!(resolve, "glUseProgram"),
                    delete_program: load_gl!(resolve, "glDeleteProgram"),
                    get_uniform_location: load_gl!(resolve, "glGetUniformLocation"),
                    get_attrib_location: load_gl!(resolve, "glGetAttribLocation"),
                    uniform1i: load_gl!(resolve, "glUniform1i"),
                    uniform2f: load_gl!(resolve, "glUniform2f"),
                    gen_buffers: load_gl!(resolve, "glGenBuffers"),
                    delete_buffers: load_gl!(resolve, "glDeleteBuffers"),
                    bind_buffer: load_gl!(resolve, "glBindBuffer"),
                    buffer_data: load_gl!(resolve, "glBufferData"),
                    enable_vertex_attrib_array: load_gl!(resolve, "glEnableVertexAttribArray"),
                    vertex_attrib_pointer: load_gl!(resolve, "glVertexAttribPointer"),
                    gen_vertex_arrays: load_gl_opt!(resolve, "glGenVertexArrays"),
                    delete_vertex_arrays: load_gl_opt!(resolve, "glDeleteVertexArrays"),
                    bind_vertex_array: load_gl_opt!(resolve, "glBindVertexArray"),
                    bind_framebuffer: load_gl_opt!(resolve, "glBindFramebuffer"),
                    bind_sampler: load_gl_opt!(resolve, "glBindSampler"),
                })
            }
        }
    }

    const VS_330: &str = "#version 330 core\n\
    uniform vec2 u_screen;\n\
    in vec2 a_pos;\n\
    in vec2 a_uv;\n\
    in vec4 a_col;\n\
    out vec2 v_uv;\n\
    out vec4 v_col;\n\
    void main() {\n\
        gl_Position = vec4(2.0 * a_pos.x / u_screen.x - 1.0, 1.0 - 2.0 * a_pos.y / u_screen.y, 0.0, 1.0);\n\
        v_uv = a_uv;\n\
        v_col = a_col;\n\
    }\n";

    const FS_330: &str = "#version 330 core\n\
    uniform sampler2D u_tex;\n\
    in vec2 v_uv;\n\
    in vec4 v_col;\n\
    out vec4 o_col;\n\
    void main() {\n\
        o_col = v_col * texture(u_tex, v_uv);\n\
    }\n";

    const VS_300_ES: &str = "#version 300 es\n\
    precision highp float;\n\
    uniform vec2 u_screen;\n\
    in vec2 a_pos;\n\
    in vec2 a_uv;\n\
    in vec4 a_col;\n\
    out vec2 v_uv;\n\
    out vec4 v_col;\n\
    void main() {\n\
        gl_Position = vec4(2.0 * a_pos.x / u_screen.x - 1.0, 1.0 - 2.0 * a_pos.y / u_screen.y, 0.0, 1.0);\n\
        v_uv = a_uv;\n\
        v_col = a_col;\n\
    }\n";

    const FS_300_ES: &str = "#version 300 es\n\
    precision mediump float;\n\
    uniform sampler2D u_tex;\n\
    in vec2 v_uv;\n\
    in vec4 v_col;\n\
    out vec4 o_col;\n\
    void main() {\n\
        o_col = v_col * texture(u_tex, v_uv);\n\
    }\n";

    const VS_120: &str = "#version 120\n\
    uniform vec2 u_screen;\n\
    attribute vec2 a_pos;\n\
    attribute vec2 a_uv;\n\
    attribute vec4 a_col;\n\
    varying vec2 v_uv;\n\
    varying vec4 v_col;\n\
    void main() {\n\
        gl_Position = vec4(2.0 * a_pos.x / u_screen.x - 1.0, 1.0 - 2.0 * a_pos.y / u_screen.y, 0.0, 1.0);\n\
        v_uv = a_uv;\n\
        v_col = a_col;\n\
    }\n";

    const FS_120: &str = "#version 120\n\
    uniform sampler2D u_tex;\n\
    varying vec2 v_uv;\n\
    varying vec4 v_col;\n\
    void main() {\n\
        gl_FragColor = v_col * texture2D(u_tex, v_uv);\n\
    }\n";

    struct GlTex {
        id: c_uint,
        size: [u32; 2],
        linear: bool,
    }

    struct GlRenderer {
        dirty: HashSet<u64>,
        clear_pending: bool,
        ctx_key: usize,
        size: (u32, u32),
        gl: GlFns,
        program: c_uint,
        u_screen: c_int,
        u_tex: c_int,
        a_pos: c_uint,
        a_uv: c_uint,
        a_col: c_uint,
        vao: c_uint,
        vbo: c_uint,
        ebo: c_uint,
        textures: HashMap<u64, GlTex>,
    }

    unsafe impl Send for GlRenderer {}

    impl Drop for GlRenderer {
        fn drop(&mut self) {
            let cur = egl_procs()
                .map(|e| unsafe { (e.get_current_context)() } as usize)
                .filter(|&k| k != 0)
                .or_else(|| glx_procs().map(|g| unsafe { (g.get_current_context)() } as usize))
                .unwrap_or(0);
            if cur != self.ctx_key {
                return;
            }
            unsafe {
                for tex in self.textures.values() {
                    (self.gl.delete_textures)(1, &tex.id);
                }
                (self.gl.delete_buffers)(2, [self.vbo, self.ebo].as_ptr());
                if let Some(delete) = self.gl.delete_vertex_arrays {
                    delete(1, &self.vao);
                }
                (self.gl.delete_program)(self.program);
            }
        }
    }

    impl GlRenderer {
        unsafe fn compile_shader(gl: &GlFns, kind: c_uint, src: &str) -> Option<c_uint> {
            unsafe {
                let s = (gl.create_shader)(kind);
                if s == 0 {
                    return None;
                }
                let ptr = src.as_ptr() as *const c_char;
                let len = src.len() as c_int;
                (gl.shader_source)(s, 1, &ptr, &len);
                (gl.compile_shader)(s);
                let mut ok = 0;
                (gl.get_shaderiv)(s, GL_COMPILE_STATUS, &mut ok);
                if ok == 0 {
                    (gl.delete_shader)(s);
                    return None;
                }
                Some(s)
            }
        }

        unsafe fn build_program(gl: &GlFns, vs_src: &str, fs_src: &str) -> Option<c_uint> {
            unsafe {
                let vs = Self::compile_shader(gl, GL_VERTEX_SHADER, vs_src)?;
                let Some(fs) = Self::compile_shader(gl, GL_FRAGMENT_SHADER, fs_src) else {
                    (gl.delete_shader)(vs);
                    return None;
                };
                let prog = (gl.create_program)();
                (gl.attach_shader)(prog, vs);
                (gl.attach_shader)(prog, fs);
                (gl.link_program)(prog);
                (gl.delete_shader)(vs);
                (gl.delete_shader)(fs);
                let mut ok = 0;
                (gl.get_programiv)(prog, GL_LINK_STATUS, &mut ok);
                if ok == 0 {
                    (gl.delete_program)(prog);
                    return None;
                }
                Some(prog)
            }
        }

        unsafe fn new(
            ctx_key: usize,
            size: (u32, u32),
            resolve: &mut impl FnMut(&str) -> Option<*mut c_void>,
        ) -> Result<Self, String> {
            unsafe {
                let gl = GlFns::load(resolve)?;
                let program = Self::build_program(&gl, VS_330, FS_330)
                    .or_else(|| Self::build_program(&gl, VS_300_ES, FS_300_ES))
                    .or_else(|| Self::build_program(&gl, VS_120, FS_120))
                    .ok_or_else(|| "failed to compile GL overlay shaders".to_string())?;
                let u_screen = (gl.get_uniform_location)(program, c"u_screen".as_ptr());
                let u_tex = (gl.get_uniform_location)(program, c"u_tex".as_ptr());
                let a_pos = (gl.get_attrib_location)(program, c"a_pos".as_ptr());
                let a_uv = (gl.get_attrib_location)(program, c"a_uv".as_ptr());
                let a_col = (gl.get_attrib_location)(program, c"a_col".as_ptr());
                if a_pos < 0 || a_uv < 0 || a_col < 0 {
                    (gl.delete_program)(program);
                    return Err("missing shader attributes".into());
                }
                let (mut vao, mut vbo, mut ebo) = (0, 0, 0);
                if let Some(gen_vao) = gl.gen_vertex_arrays {
                    gen_vao(1, &mut vao);
                }
                (gl.gen_buffers)(1, &mut vbo);
                (gl.gen_buffers)(1, &mut ebo);
                Ok(Self {
                    dirty: HashSet::new(),
                    clear_pending: false,
                    ctx_key,
                    size,
                    gl,
                    program,
                    u_screen,
                    u_tex,
                    a_pos: a_pos as c_uint,
                    a_uv: a_uv as c_uint,
                    a_col: a_col as c_uint,
                    vao,
                    vbo,
                    ebo,
                    textures: HashMap::new(),
                })
            }
        }

        unsafe fn clear_all(&mut self) {
            for t in self.textures.drain().map(|(_, v)| v) {
                unsafe { (self.gl.delete_textures)(1, &t.id) };
            }
        }

        unsafe fn apply(&mut self, op: TexOp) {
            let gl = &self.gl;
            match op {
                TexOp::ClearAll => unsafe { self.clear_all() },
                TexOp::Free(id) => {
                    if let Some(t) = self.textures.remove(&id) {
                        unsafe { (gl.delete_textures)(1, &t.id) };
                    }
                }
                TexOp::Set(t) => unsafe {
                    let [w, h] = t.size;
                    if util::validate_tex_rgba(t.size, t.rgba.len()).is_none() {
                        return;
                    }
                    const GL_PIXEL_UNPACK_BUFFER: c_uint = 0x88EC;
                    const GL_PIXEL_UNPACK_BUFFER_BINDING: c_uint = 0x88EF;
                    let mut prev_tex = 0;
                    let mut prev_align = 4;
                    let mut prev_row_len = 0;
                    let mut prev_skip_px = 0;
                    let mut prev_skip_rows = 0;
                    let mut prev_pbo = 0;
                    (gl.get_integerv)(GL_TEXTURE_BINDING_2D, &mut prev_tex);
                    (gl.get_integerv)(GL_UNPACK_ALIGNMENT, &mut prev_align);
                    (gl.get_integerv)(GL_UNPACK_ROW_LENGTH, &mut prev_row_len);
                    (gl.get_integerv)(GL_UNPACK_SKIP_PIXELS, &mut prev_skip_px);
                    (gl.get_integerv)(GL_UNPACK_SKIP_ROWS, &mut prev_skip_rows);
                    (gl.get_integerv)(GL_PIXEL_UNPACK_BUFFER_BINDING, &mut prev_pbo);

                    if prev_pbo != 0 {
                        (gl.bind_buffer)(GL_PIXEL_UNPACK_BUFFER, 0);
                    }
                    (gl.pixel_storei)(GL_UNPACK_ALIGNMENT, 1);
                    (gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, 0);
                    (gl.pixel_storei)(GL_UNPACK_SKIP_PIXELS, 0);
                    (gl.pixel_storei)(GL_UNPACK_SKIP_ROWS, 0);

                    let filter = if t.linear { GL_LINEAR } else { GL_NEAREST };
                    match t.pos {
                        Some([x, y]) => {
                            if let Some(tex) = self.textures.get_mut(&t.id) {
                                if util::validate_tex_subrect([x, y], t.size, tex.size) {
                                    tex.linear = t.linear;
                                    (gl.bind_texture)(GL_TEXTURE_2D, tex.id);
                                    (gl.tex_parameteri)(
                                        GL_TEXTURE_2D,
                                        GL_TEXTURE_MIN_FILTER,
                                        filter,
                                    );
                                    (gl.tex_parameteri)(
                                        GL_TEXTURE_2D,
                                        GL_TEXTURE_MAG_FILTER,
                                        filter,
                                    );
                                    (gl.tex_sub_image_2d)(
                                        GL_TEXTURE_2D,
                                        0,
                                        x as c_int,
                                        y as c_int,
                                        w as c_int,
                                        h as c_int,
                                        GL_RGBA,
                                        GL_UNSIGNED_BYTE,
                                        t.rgba.as_ptr().cast(),
                                    );
                                }
                            }
                        }
                        None => {
                            let gl_id = if let Some(old) = self.textures.get(&t.id) {
                                old.id
                            } else {
                                let mut new_id = 0;
                                (gl.gen_textures)(1, &mut new_id);
                                new_id
                            };
                            (gl.bind_texture)(GL_TEXTURE_2D, gl_id);
                            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, filter);
                            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, filter);
                            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
                            (gl.tex_parameteri)(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
                            (gl.tex_image_2d)(
                                GL_TEXTURE_2D,
                                0,
                                GL_RGBA as c_int,
                                w as c_int,
                                h as c_int,
                                0,
                                GL_RGBA,
                                GL_UNSIGNED_BYTE,
                                t.rgba.as_ptr().cast(),
                            );
                            self.textures.insert(
                                t.id,
                                GlTex {
                                    id: gl_id,
                                    size: t.size,
                                    linear: t.linear,
                                },
                            );
                        }
                    }

                    if prev_pbo != 0 {
                        (gl.bind_buffer)(GL_PIXEL_UNPACK_BUFFER, prev_pbo as c_uint);
                    }
                    (gl.pixel_storei)(GL_UNPACK_ALIGNMENT, prev_align);
                    (gl.pixel_storei)(GL_UNPACK_ROW_LENGTH, prev_row_len);
                    (gl.pixel_storei)(GL_UNPACK_SKIP_PIXELS, prev_skip_px);
                    (gl.pixel_storei)(GL_UNPACK_SKIP_ROWS, prev_skip_rows);
                    (gl.bind_texture)(GL_TEXTURE_2D, prev_tex as c_uint);
                },
            }
        }

        unsafe fn draw(&mut self, frame: &Frame) {
            let gl = &self.gl;
            unsafe {
                let mut prev_prog = 0;
                let mut prev_active_tex = 0;
                let mut prev_tex = 0;
                let mut prev_sampler = 0;
                let mut prev_vao = 0;
                let mut prev_vbo = 0;
                let mut prev_ebo = 0;
                let mut prev_draw_fbo = 0;
                let mut prev_read_fbo = 0;
                let mut prev_vp = [0i32; 4];
                let mut prev_scissor = [0i32; 4];
                let mut prev_poly = [GL_FILL as c_int; 2];
                let mut prev_src_rgb = 0;
                let mut prev_dst_rgb = 0;
                let mut prev_src_a = 0;
                let mut prev_dst_a = 0;
                let mut prev_eq_rgb = 0;
                let mut prev_eq_a = 0;

                (gl.get_integerv)(GL_CURRENT_PROGRAM, &mut prev_prog);
                (gl.get_integerv)(GL_ACTIVE_TEXTURE, &mut prev_active_tex);
                (gl.active_texture)(GL_TEXTURE0);
                (gl.get_integerv)(GL_TEXTURE_BINDING_2D, &mut prev_tex);
                if gl.bind_sampler.is_some() {
                    (gl.get_integerv)(GL_SAMPLER_BINDING, &mut prev_sampler);
                }
                if gl.bind_vertex_array.is_some() {
                    (gl.get_integerv)(GL_VERTEX_ARRAY_BINDING, &mut prev_vao);
                }
                (gl.get_integerv)(GL_ARRAY_BUFFER_BINDING, &mut prev_vbo);
                (gl.get_integerv)(GL_ELEMENT_ARRAY_BUFFER_BINDING, &mut prev_ebo);
                if gl.bind_framebuffer.is_some() {
                    (gl.get_integerv)(GL_DRAW_FRAMEBUFFER_BINDING, &mut prev_draw_fbo);
                    (gl.get_integerv)(GL_READ_FRAMEBUFFER_BINDING, &mut prev_read_fbo);
                }
                (gl.get_integerv)(GL_VIEWPORT, prev_vp.as_mut_ptr());
                (gl.get_integerv)(GL_SCISSOR_BOX, prev_scissor.as_mut_ptr());
                if gl.polygon_mode.is_some() {
                    (gl.get_integerv)(GL_POLYGON_MODE, prev_poly.as_mut_ptr());
                }
                (gl.get_integerv)(GL_BLEND_SRC_RGB, &mut prev_src_rgb);
                (gl.get_integerv)(GL_BLEND_DST_RGB, &mut prev_dst_rgb);
                (gl.get_integerv)(GL_BLEND_SRC_ALPHA, &mut prev_src_a);
                (gl.get_integerv)(GL_BLEND_DST_ALPHA, &mut prev_dst_a);
                (gl.get_integerv)(GL_BLEND_EQUATION_RGB, &mut prev_eq_rgb);
                (gl.get_integerv)(GL_BLEND_EQUATION_ALPHA, &mut prev_eq_a);

                let was_blend = (gl.is_enabled)(GL_BLEND) != 0;
                let was_scissor = (gl.is_enabled)(GL_SCISSOR_TEST) != 0;
                let was_depth = (gl.is_enabled)(GL_DEPTH_TEST) != 0;
                let was_stencil = (gl.is_enabled)(GL_STENCIL_TEST) != 0;
                let was_cull = (gl.is_enabled)(GL_CULL_FACE) != 0;
                let was_srgb = (gl.is_enabled)(GL_FRAMEBUFFER_SRGB) != 0;

                if let Some(bind_fbo) = gl.bind_framebuffer {
                    bind_fbo(GL_DRAW_FRAMEBUFFER, 0);
                }
                if let Some(bind_sampler) = gl.bind_sampler {
                    bind_sampler(0, 0);
                }
                (gl.enable)(GL_BLEND);
                (gl.blend_equation_separate)(GL_FUNC_ADD, GL_FUNC_ADD);
                (gl.blend_func_separate)(
                    GL_ONE,
                    GL_ONE_MINUS_SRC_ALPHA,
                    GL_ONE_MINUS_DST_ALPHA,
                    GL_ONE,
                );
                (gl.enable)(GL_SCISSOR_TEST);
                (gl.disable)(GL_DEPTH_TEST);
                (gl.disable)(GL_STENCIL_TEST);
                (gl.disable)(GL_CULL_FACE);
                if was_srgb {
                    (gl.disable)(GL_FRAMEBUFFER_SRGB);
                }
                if let Some(poly) = gl.polygon_mode {
                    poly(GL_FRONT_AND_BACK, GL_FILL);
                }

                let (w, h) = (self.size.0 as c_int, self.size.1 as c_int);
                let ppp = frame.pixels_per_point.max(0.1);
                (gl.viewport)(0, 0, w, h);
                (gl.use_program)(self.program);
                (gl.uniform2f)(
                    self.u_screen,
                    self.size.0 as f32 / ppp,
                    self.size.1 as f32 / ppp,
                );
                (gl.uniform1i)(self.u_tex, 0);

                if let Some(bind_vao) = gl.bind_vertex_array {
                    bind_vao(self.vao);
                }
                (gl.bind_buffer)(GL_ARRAY_BUFFER, self.vbo);
                (gl.bind_buffer)(GL_ELEMENT_ARRAY_BUFFER, self.ebo);
                (gl.enable_vertex_attrib_array)(self.a_pos);
                (gl.vertex_attrib_pointer)(
                    self.a_pos,
                    2,
                    GL_FLOAT,
                    GL_FALSE,
                    VERTEX_SIZE as c_int,
                    std::ptr::null(),
                );
                (gl.enable_vertex_attrib_array)(self.a_uv);
                (gl.vertex_attrib_pointer)(
                    self.a_uv,
                    2,
                    GL_FLOAT,
                    GL_FALSE,
                    VERTEX_SIZE as c_int,
                    8usize as *const c_void,
                );
                (gl.enable_vertex_attrib_array)(self.a_col);
                (gl.vertex_attrib_pointer)(
                    self.a_col,
                    4,
                    GL_UNSIGNED_BYTE,
                    1,
                    VERTEX_SIZE as c_int,
                    16usize as *const c_void,
                );

                for m in &frame.meshes {
                    if m.indices.is_empty() || m.vertices.is_empty() {
                        continue;
                    }
                    let Some([sx, sy, sw, sh]) =
                        util::gl_scissor_rect(m.clip, ppp, self.size.0, self.size.1)
                    else {
                        continue;
                    };
                    let Some(tex) = self.textures.get(&m.texture) else {
                        continue;
                    };
                    (gl.scissor)(sx, sy, sw, sh);
                    (gl.bind_texture)(GL_TEXTURE_2D, tex.id);
                    (gl.buffer_data)(
                        GL_ARRAY_BUFFER,
                        m.vertices.len() as isize,
                        m.vertices.as_ptr().cast(),
                        GL_STREAM_DRAW,
                    );
                    (gl.buffer_data)(
                        GL_ELEMENT_ARRAY_BUFFER,
                        (m.indices.len() * 4) as isize,
                        m.indices.as_ptr().cast(),
                        GL_STREAM_DRAW,
                    );
                    (gl.draw_elements)(
                        GL_TRIANGLES,
                        m.indices.len() as c_int,
                        GL_UNSIGNED_INT,
                        std::ptr::null(),
                    );
                }

                (gl.use_program)(prev_prog as c_uint);
                if let Some(bind_vao) = gl.bind_vertex_array {
                    bind_vao(prev_vao as c_uint);
                }
                (gl.bind_buffer)(GL_ARRAY_BUFFER, prev_vbo as c_uint);
                (gl.bind_buffer)(GL_ELEMENT_ARRAY_BUFFER, prev_ebo as c_uint);
                if let Some(bind_sampler) = gl.bind_sampler {
                    bind_sampler(0, prev_sampler as c_uint);
                }
                (gl.bind_texture)(GL_TEXTURE_2D, prev_tex as c_uint);
                (gl.active_texture)(prev_active_tex as c_uint);
                if let Some(bind_fbo) = gl.bind_framebuffer {
                    bind_fbo(GL_DRAW_FRAMEBUFFER, prev_draw_fbo as c_uint);
                    bind_fbo(GL_READ_FRAMEBUFFER, prev_read_fbo as c_uint);
                }
                (gl.viewport)(prev_vp[0], prev_vp[1], prev_vp[2], prev_vp[3]);
                (gl.scissor)(
                    prev_scissor[0],
                    prev_scissor[1],
                    prev_scissor[2],
                    prev_scissor[3],
                );
                if let Some(poly) = gl.polygon_mode {
                    poly(GL_FRONT_AND_BACK, prev_poly[0] as c_uint);
                }
                (gl.blend_equation_separate)(prev_eq_rgb as c_uint, prev_eq_a as c_uint);
                (gl.blend_func_separate)(
                    prev_src_rgb as c_uint,
                    prev_dst_rgb as c_uint,
                    prev_src_a as c_uint,
                    prev_dst_a as c_uint,
                );
                let restore_cap = |cap, on| {
                    if on {
                        (gl.enable)(cap);
                    } else {
                        (gl.disable)(cap);
                    }
                };
                restore_cap(GL_BLEND, was_blend);
                restore_cap(GL_SCISSOR_TEST, was_scissor);
                restore_cap(GL_DEPTH_TEST, was_depth);
                restore_cap(GL_STENCIL_TEST, was_stencil);
                restore_cap(GL_CULL_FACE, was_cull);
                if was_srgb {
                    (gl.enable)(GL_FRAMEBUFFER_SRGB);
                }
            }
        }

        unsafe fn read_screenshot_rgb(&self) -> Option<(u32, u32, Vec<u8>)> {
            let (w, h) = self.size;
            let bytes = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
            let mut rgba = vec![0u8; bytes];
            let gl = &self.gl;
            unsafe {
                let mut prev_read_fbo = 0;
                let mut prev_align = 4;
                if gl.bind_framebuffer.is_some() {
                    (gl.get_integerv)(GL_READ_FRAMEBUFFER_BINDING, &mut prev_read_fbo);
                }
                (gl.get_integerv)(GL_PACK_ALIGNMENT, &mut prev_align);
                if let Some(bind_fbo) = gl.bind_framebuffer {
                    bind_fbo(GL_READ_FRAMEBUFFER, 0);
                }
                (gl.pixel_storei)(GL_PACK_ALIGNMENT, 1);
                (gl.read_pixels)(
                    0,
                    0,
                    w as c_int,
                    h as c_int,
                    GL_RGBA,
                    GL_UNSIGNED_BYTE,
                    rgba.as_mut_ptr().cast(),
                );
                (gl.pixel_storei)(GL_PACK_ALIGNMENT, prev_align);
                if let Some(bind_fbo) = gl.bind_framebuffer {
                    bind_fbo(GL_READ_FRAMEBUFFER, prev_read_fbo as c_uint);
                }
            }
            Some((w, h, rgba_flip_to_rgb(&rgba, w, h)))
        }
    }

    pub(crate) fn rgba_flip_to_rgb(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
        let w = width as usize;
        let h = height as usize;
        let row_bytes = w.saturating_mul(4);
        if row_bytes == 0 || rgba.len() < row_bytes.saturating_mul(h) {
            return Vec::new();
        }
        let mut rgb = Vec::with_capacity(w.saturating_mul(h).saturating_mul(3));
        for y in (0..h).rev() {
            let row = &rgba[y * row_bytes..(y + 1) * row_bytes];
            for px in row.chunks_exact(4) {
                rgb.extend_from_slice(&px[..3]);
            }
        }
        rgb
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn gl_scissor_rect_flips_y_and_clamps() {
            assert_eq!(
                util::gl_scissor_rect([10.0, 20.0, 110.0, 70.0], 1.0, 800, 600),
                Some([10, 530, 100, 50])
            );
            assert_eq!(
                util::gl_scissor_rect([0.0, 0.0, 100.0, 50.0], 2.0, 800, 600),
                Some([0, 500, 200, 100])
            );
            assert_eq!(
                util::gl_scissor_rect([100.0, 20.0, 50.0, 70.0], 1.0, 800, 600),
                None
            );
        }

        #[test]
        fn rgba_flip_to_rgb_reverses_rows_and_drops_alpha() {
            // 2x2 image: bottom row (GL row 0) = red, green; top row (GL row 1) = blue, white
            let rgba = [
                255, 0, 0, 255, 0, 255, 0, 128, // y=0 (bottom)
                0, 0, 255, 255, 255, 255, 255, 0, // y=1 (top)
            ];
            assert_eq!(
                rgba_flip_to_rgb(&rgba, 2, 2),
                vec![
                    0, 0, 255, 255, 255, 255, // top row first
                    255, 0, 0, 0, 255, 0, // bottom row second
                ]
            );
            assert!(rgba_flip_to_rgb(&rgba[..4], 2, 2).is_empty());
        }
    }
}
