# smiley.exe 0.4.0-rc.1 roadmap

Historical engineering roadmap and validation log for the 0.4.0 release candidates. See CHANGELOG.md and AFTER-ACTION.md for the stable release scope and remaining validation.

## Library and usability

- [x] Replace the current library layout with a responsive tile/grid view. Use consistent thumbnail sizing, title, selection and hover/focus states. Preserve easy access to Apply, Customize and Remove.
- [x] Allow imported wallpapers to be renamed inside Smiley. Persist a display-name override per wallpaper ID, leave the original imported manifest/assets untouched, and preserve settings, trust, and active selection across restarts.
- [x] Improve scrolling smoothness and responsiveness. Handle mouse wheel and keyboard navigation, clipping and resizing; avoid rebuilding the entire tile grid on scroll, and cache thumbnails within a bounded memory budget.
- [x] Polish overall layout, spacing, DPI scaling, accessibility, empty states, settings and library interactions.

- [x] Add persistent Favorites: a star toggle on each wallpaper tile and an All/Favorites filter. Save by stable package ID across renaming and restart; remove the favorite entry when the imported wallpaper is removed.
- [x] Add instant library search: a native text field filtering wallpaper names (including renamed display names), with case-insensitive matching, a clear button, keyboard focus shortcut and helpful empty results. Combine search with the Favorites filter; filter in memory without a browser or repeated directory scans.

## Creative direction

**Strict visual rule:** Authentic late-1990s / early-2000s desktop utility aesthetic throughout. Use chunky, crisp retro controls, restrained pixel-style graphics and simple terminal typography. No modern glassmorphism, elaborate transitions, animated starfield, particles, heavy effects, excessive easing or motion-heavy decorations. The boot, XD hop and goodbye are brief, simple sprite-like sequences; use a few readable frames, no exaggerated squash-and-stretch. Keep normal interactions instant and static.

- [x] Replace the purple-heavy HTML-like appearance with a cohesive native retro terminal look: luminous green accents and text on OLED-black surfaces, with a subtle gradient starfield background. Prefer a static or cached lightweight background, crisp native controls, clear contrast and readable text.
- [x] Create a brief Windows XP-era or older computer boot-inspired startup sequence featuring the original Smiley logo and “smiley.exe” booting up. Do not imitate Microsoft's exact assets or add artificial delay. Let users skip animation and respect reduced-motion settings.
- [x] Add a prominent SHUTDOWN button to exit Smiley (never shut down Windows). Show an uncanny frowning variant of the Smiley logo and the exact confirmation: “are you sure u want to boot smiley.exe down?” Keep Cancel available and safe by default.
- [x] On confirmed exit, briefly show the tongue-out Smiley and “okay bye loser” before graceful shutdown. The sequence should be brief enough to be an Easter egg, not a blocking feature. Preserve tray reopening and a separate normal close-window action, which leaves wallpaper playback running.

- [x] On a confirmed successful wallpaper change, briefly show the Smiley mascot with an XD expression (squeezed-shut X eyes and delighted open grin), combined with a small, playful upward hop and soft landing (simple stepped retro animation), then return to its normal position and smile. Keep the full reaction brief, about 400-700 ms, triggered only after each successful wallpaper change, not during selection or failure. Respect reduced-motion settings by showing just the XD expression. Use a cached icon variant, bounded temporary animation timer and local repaint; cancel the timer on completion or when the UI hides/closes. No continuous animation loop.

## Naming decision

Owner decision: use smiley.exe as the boot-screen and interface identity throughout. Keep the existing executable and application architecture. The name accurately reflects a Windows application, not an operating system.

## Engineering acceptance

- Keep native Rust/Win32 management UI, independent host and native wallpaper path. WebView2 only for web wallpaper content.
- Preserve all current library imports, wallpaper customization, native rendering, safe removal, pause/resume and desktop input.
- No persistent animated background or render loop when idle; stop UI animations when closed, hidden or minimized. Do not initialize extra browser processes for the UI.
- Verify persistence and reset behavior of renamed entries, tile scrolling and resizing at high DPI, shutdown cancellation and graceful exit; test playback remains when only closing the library.
- Repeat the memory/CPU and responsiveness checks against the recorded 0.2.1 benchmark under equivalent conditions. Do not trade away core performance to polish the interface.

Implementation complete. Physical desktop and long-duration validation remain open.







## December 25, 2026 — Priority: video loop black flash

- [x] Installed 0.3.2 on December 24 at 6:53 p.m. Central. Start Menu, running GUI and host point to 0.3.2; binary hashes, 67 package IDs, settings hash and selected RedRaptor were verified unchanged. The video helper is installed; actual video playback awaits owner selection and visual testing.
- [x] Owner physically tested 0.3.2 on December 24 at 7:00 p.m. Central and reported apparent success resolving the black flash. Automated tests captured zero black samples in 21 boundaries of test clips. Extended testing across all formats, devices and resolutions remains unverified.
- Deferred: only if the black flash recurs, use Astra HIGH to diagnose the actual affected files at native resolution. Keep the Media Engine frame-server/D3D11 flip swap chain and verify real displayed frames, never just playback events.

## Candidate for owner validation

- [x] Implement native video brightness and saturation with per-package persistence and neutral Reset.
- [x] Retain the last frame across seeks and bypass the filter at neutral.
- [x] Route tray Exit through SHUTDOWN and support Open Smiley and Pause/Resume.
- [x] Discover complete video packages in both Lively locations.
- [x] Compare the 0.3.2 baseline and candidate on the same display.
- [ ] Physically verify Explorer gestures, shell restart, startup, audio, high-DPI and multi-monitor behavior.
- [ ] Complete an overnight soak and owner review before deciding on release. Publication requires separate authorization.

## RELEASE BLOCKER — Owner desktop icon disappearance (December 25, 2026)

- [ ] Owner reported that desktop icons disappear completely after clicking the desktop on installed 0.4.0-rc.1. Do not publish pending reproduction, root cause, and physical verification.
- Read-only inspection after host exit: Explorer HideIcons=0; raised desktop has SHELLDLL_DefView and WorkerW siblings. No desktop icon-hiding Windhawk mod was found in the enumerated installed mods. Actual failing z-order and icon visibility were not captured because the host was offline.
- Investigate Explorer raised-desktop sibling Z-order/activation, icon-list visibility and wallpaper hit testing before and after a real click. Existing host checks placement geometry and parent, but not sibling Z-order. This is a hypothesis, not a confirmed root cause. Preserve cursor tracking, clicks, desktop selection, icon dragging and context menus. Test affected wallpaper and all backends; restore original desktop settings and do not use a polling or forced-focus workaround.

**Confirmed live reproduction, December 25 at 08:13 CST:** Owner physically clicked desktop and reported all icons gone. Smiley 0.4.0-rc.1 was playing native video at 3840x2400. Initial correct Progman child Z-order on host launch (top to bottom): SHELLDLL_DefView, Smiley.Media, WorkerW. Failing order: Smiley.Media, SHELLDLL_DefView, WorkerW. Both SHELLDLL_DefView and its SysListView32 child were still visible; HideIcons=0. Same player HWND/PID before and after. Therefore the wallpaper is covering the icon view, not hiding or deleting icons. Host placement check (`engine/src/bin/smiley-host.rs`) checks parent and geometry but does not verify sibling order; placement in `engine/src/desktop.rs` uses SetWindowPos after the icon view only on initial/replacement cases. Exact trigger for promotion still needs diagnosis. Implement event-driven no-activation order protection or a narrowly scoped repair, with raised/classic layout handling, and no focus stealing or persistent hot polling. Demonstrate repeated real desktop click/drag, right click, Win+D, pause/resume, switching and Explorer restart on the affected machine. Preserve 0.4.0-rc.1 installer and existing data; release remains blocked.

- [x] RC2 owner acceptance: clicked desktop, drag-selected, video loop spot-check, switched wallpapers, imported and applied an image. All reported good. 55 observed layer samples had zero above-icon results. Additional hardware and long-duration testing remain open.
