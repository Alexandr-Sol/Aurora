---
name: review-steamoxide-native-ffi
description: Review SteamOxide changes to vk_overlay, gl_overlay, steamclient, steamhost, html_shim, html_helper, vendor/egui, or any unsafe/FFI code for ABI safety, symbol exports, thread boundaries, teardown, and anti-cheat compliance.
---

# Review SteamOxide native FFI

1. Trace the changed call path against [ARCHITECTURE.md](../../../ARCHITECTURE.md). Identify which process and thread executes each changed function: game render thread, Wine/Proton thread, Vulkan loader, Wayland/X11 compositor, `steamhost`, `html_helper`, or SteamOxide desktop IPC thread.
2. Check C ABI and symbol export boundaries:
   - Verify `extern "C"` entrypoints catch panics (`catch_unwind`) or stay panic-free so unwinding never crosses FFI.
   - Verify `gl_overlay` keeps `vk_overlay` on `default-features = false` so no `vk*` entrypoints leak into `LD_PRELOAD`.
   - When `crates/steamclient/src/overlay/wire.rs` or `util.rs` changes, verify framing and constants across `client::ingame`, `apps/desktop/src/ingame.rs`, `vk_overlay`, `gl_overlay`, and `steamclient`.
3. Account for every added or modified `unsafe` block, `unsafe fn`, and `unsafe impl Send/Sync`: verify pointer validity, null checks, alignment, buffer lengths, aliasing, callback lifetime, thread affinity, partial initialization, and teardown cleanup. Record the upheld invariant in a `// SAFETY:` comment (or `# Safety` doc section on `unsafe fn`).
4. Verify failure containment and Wayland/Wine lifecycle:
   - Missing optional libraries (`dlopen`), probe `VkInstance` teardown, `BadSurface` recovery, or disconnected overlay pipes fail gracefully without crashing the host game or desktop client.
   - Keep `vendor/` edits narrowly scoped and documented in [vendor/README.md](../../../vendor/README.md).
5. Confirm compliance with [docs/steam-compatibility.md](../../../docs/steam-compatibility.md): overlays run strictly in userspace below Wine/Proton without bypassing, hooking, or altering VAC, EAC, or BattlEye.
6. Link every changed contract to concrete verification and report evidence tiers separately: Rust tests, Linux runtime builds, MinGW 64/32-bit `steamclient` builds, and live Vulkan/OpenGL/Proton runs (marking untested live games as `pending`).
