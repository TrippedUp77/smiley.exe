# smiley.exe compatibility

## 0.4.3 stable: bundled Favorites scope

- The native BlackHole Spectacle package is Event Horizon v1.0.0, Windows x64 DX12, unchanged from its official release. The original MIT license and original dependency notice archive accompany it. It is not the HTML version or a video recording.
- Independent receipts govern all three bundled Favorites. A stale aggregate-only marker is not a successful per-item registration. Valid individual receipts still preserve past unstar/delete actions, including across rollback; copied valid individual receipts are not presumed to be accidents.
- Registration never plays or trusts a package. The exact approved Event Horizon executable with original empty arguments joins the capture-safe pointer-click allowlist; other native packages remain move-only. Live device/driver and desktop click behavior must be validated separately.


## 0.4.2 stable: recovery boundaries

- Windows 11 x64 remains the target. The bundled native wallpapers and playback/trust model are unchanged.
- Unreadable per-wallpaper settings and tag metadata are preserved. Optional Web controls may be unavailable without blocking the page itself. Playback retries temporary preference read failures only while needed; the usual idle path is unchanged.
- Structurally damaged imports are shown with their ID and error. Playback remains unavailable; explicit deletion and reimport of the original is the supported repair. Healthy packages still undergo the existing pre-launch digest verification.
- Startup recovery restores verified incomplete removals only into missing locations with the tray host exited. It does not grant trust or select a recovered package. Ambiguous legacy numeric stages, mismatched packages, collisions and partially disposed committed removals require manual review.
- Critical one-shot UI payloads are retained across a modal dialog; pointer-bearing messages and ordinary timer/paint traffic are not queued. No new rendering support, service, benchmark claim or general UI redesign is included.

## 0.4.1 stable: changes and boundaries

- Windows 11 x64 remains the target. Both bundled Raptor wallpapers are the verified original native DX12 Input Fix ZIPs. Playback still requires user selection and approval.
- The new first-launch registration can star a matching copy that was previously unstarred. Successful registration receipts preserve later deletion and unstar choices, including across rollback; deletion history from before the feature is not known. Invalid archive or preference metadata remains a repairable error, not a grant of trust.
- Updates from 0.4.1 require replacement role readiness before pointer publication. Existing RC7 installations can upgrade, but their initiating updater does not acquire the new guarantees retroactively. Stable release checks consult the stable release endpoint. The installer is unsigned.
- Settings reads fail without silently replacing unrelated values, the host retries transient failures, and pointer forwarding is limited to active interactive players. These changes do not imply new rendering support or measured performance gains. See [historical validation](AFTER-ACTION.md) for prior test scope.

## Original migration inventory (0.4.0-rc.1)

The original 51 copied packages contain 49 local HTML entry points and two native executables. The 43 pages with LivelyProperties.json also contain a livelyPropertyListener reference. The files define 383 sliders, 122 checkboxes, 96 indexed dropdowns, 61 colors, three folder dropdowns, four buttons, two text boxes and 149 labels.

The table counts declared controls excluding labels, including disabled and host-handled controls. A WebGL marker means the package includes a WebGL or shader reference in local HTML or JavaScript outside the theme metadata. It does not prove the renderer was active. The Fluids test also checked the live drawing buffer and context. Box Kitten includes an MP4 and Music TV (LQ) includes the tested WebM. Neither package is a standalone video entry.

| Imported title | Entry type | Controls | Historical live checks (0.4.0-rc.1) |
|---|---|---:|---|
| Arasaka Terminal | HTML | 0 | — |
| ASCII Bloom | HTML | 9 | — |
| ASCII Shark | HTML + WebGL | 25 | Custom canvas glyph |
| Aurora Borealis | HTML + WebGL | 8 | — |
| Box Kitten | HTML | 0 | MP4 asset only |
| Bubble Drift | HTML + WebGL | 16 | — |
| Dark Aquarium | HTML + WebGL | 19 | — |
| Digital Forest | HTML | 28 | — |
| Dot Matrix | HTML + WebGL | 10 | — |
| Echo Rings | HTML | 21 | — |
| Field Lines | HTML | 8 | — |
| Field Tracker | HTML | 20 | — |
| Fluids | HTML + WebGL | 19 | WebGL state, panel, restart and reset |
| Frame Tunnel | HTML | 30 | — |
| Galaxy Atlas | HTML + WebGL | 26 | — |
| Gargantua | HTML + WebGL | 22 | — |
| Glowwood | HTML + WebGL | 4 | Variety and glow actions |
| Holo Insects | HTML | 25 | — |
| Iris | HTML | 11 | — |
| Kaleidoscope | HTML + WebGL | 19 | — |
| LED Wall | HTML + WebGL | 24 | — |
| Light Tubes | HTML + WebGL | 20 | — |
| Liquid Contour | HTML + WebGL | 24 | — |
| Living Room | HTML + WebGL | 5 | — |
| Matrix Rain Customizable | HTML | 3 | — |
| Medusae | HTML + WebGL | 0 | — |
| Music Tunnel | HTML + WebGL | 7 | — |
| Music TV (LQ) | HTML + WebGL | 4 | WebM asset only |
| Mycelium | HTML + WebGL | 22 | — |
| Neo Tokyo | HTML + WebGL | 14 | — |
| Neon Skyline | HTML | 3 | — |
| Night Garden | HTML + WebGL | 12 | — |
| Orbit Defense | HTML | 4 | — |
| Parallax.js | HTML | 0 | — |
| Periodic Table | HTML | 0 | — |
| Polygon Run | HTML | 40 | — |
| Rain | HTML + WebGL | 16 | — |
| raptorDinoEye Amber - Input Fix Test | Native DX12 | 0 | DX12 placement and click response |
| Red Iris Raptor - Input Fix Test | Native DX12 | 0 | DX12 placement and click response |
| Simple System | HTML + WebGL | 0 | — |
| Soap Film | HTML + WebGL | 17 | — |
| Star Atlas | HTML + WebGL | 11 | — |
| The Hill | HTML + WebGL | 8 | — |
| Tide Pool | HTML + WebGL | 14 | — |
| Triangles & Light | HTML + WebGL | 6 | — |
| UFO Trail | HTML | 6 | — |
| Warp Stream | HTML + WebGL | 19 | — |
| Wild Bloom | HTML + WebGL | 29 | — |
| Wire Spider | HTML | 29 | — |
| Wisps | HTML | 9 | — |
| Zorp Pop | HTML | 5 | — |

## Playback boundaries

- **Web** uses a separate muted WebView2 process with its own profile per package. The property bridge sends typed changes, relative folder paths, one-time button events and playback notifications. Settings load from Smiley overrides, then the copied display-specific Lively values, then package defaults. Reset uses package defaults. The built-in restore action is provided by the footer. The bridge expects a top-level listener and retries briefly for delayed initialization. Wallpapers may ignore synthetic mouse or pointer events.
- **Host services** do not supply audio spectrum data, now-playing metadata, system telemetry, keyboard input or an emulation of every Lively plugin. Known affected controls are disabled. For example, Fluids exposes 19 properties and its Audio Visualiser requires the unavailable audio feed. Other pages may depend on these services, network access or remote assets.
- **Native** supports a direct Win32 application window owned by the launched process. Original arguments are forwarded. Launcher handoffs, UAC prompts and arbitrary in-app customization protocols are unsupported. The exact two Input Fix builds and the capture-free Event Horizon native build with original empty arguments accept movement and left-clicks. Other native applications only receive movement. Closing the library releases the UI while the independent host continues.
- **Video** uses Windows Media Foundation. The player accepts MP4, WMV, MOV, M4V, WebM and MKV subject to installed codecs. Brightness and Saturation use a single D3D11 shader pass on new frames when either value differs from 100%. Neutral playback bypasses it. Processing requires BGRA shader-load and render-target support. Scaling offers fit, fill and crop, or stretch. Media Foundation handles looping. The Direct3D 11 presenter retains the displayed frame until another decoded frame is available. A short hold can still occur at a seek. Volume starts muted and appears only for an audio stream. Rate controls depend on reported support and are limited to 0.25× through 2×. Both tested files were silent. Audio playback, other codecs and hardware decode were not verified. Video requires a compatible Direct3D 11 device.
- **Pictures** use GDI+ with fill and crop. GIF is first frame only. Unsupported portable package types can be archived. Unrecognized files, absolute external references and streaming URLs cannot be played.
- **Explorer** hosts one selected display at a time. The raised Windows 11 desktop layout was tested. Classic WorkerW layouts, physical icon gestures, lock/sleep transitions, Explorer restart and additional displays need separate validation. Coverage uses window rectangles and can misclassify shaped or translucent windows. Hiding an arbitrary executable may leave its renderer running. Stop mode releases the player. There is no universal frame-rate cap.
- **Trust** is per package fingerprint. A native job limits lifetime and does not provide security isolation. Local pages can request network resources. Popups, external navigation, downloads and permission requests are restricted. Review new code before approving it.
- **Import** accepts a portable directory or ZIP with one LivelyInfo.json, or a standalone supported image or video. Archive limits include 2 GiB compressed and expanded size, 10,000 entries, 2 MiB JSON and stored or deflated files. Import rejects links, traversal, conflicting paths and device names. Lively discovery scans `wallpapers` and manifest-based video packages under `SaveData\wptmp`. The latter skips writer-locked, missing, temporary and structurally incomplete files. Unknown-length WebM segments are excluded from this automatic scan. Structural checks cannot guarantee decoding. Store-layout discovery has not been independently verified.

See [Validation](AFTER-ACTION.md) for the test methods.
