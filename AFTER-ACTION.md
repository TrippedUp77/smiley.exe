# Smiley 0.4.0-rc.1 · Engineering handoff

This is a local candidate for owner review. No production install or publication is part of the pass. The existing Rust host, green OLED interface, yellow mascot, boot sequence and “Because it makes you smile.” tagline remain in place. See BENCHMARK.md for method, sample counts, variations and limits.

## Findings and changes

- An upgrade moved Start to the candidate while a mock login shortcut still launched 0.3.2. Setup now retargets existing, matching installed Startup and desktop links. It checks both executable and icon, skips custom arguments and leaves disabled options alone.

- The tray already had a Win32 menu. Its Exit command quit the host directly. It now opens or restores one library and routes Exit into the existing confirmation. The command-line quit operation remains available for automation. Handle the Explorer TaskbarCreated notification on the window procedure path as well as in the queue.
- Discovery stopped at the normal wallpapers directory and missed completed video packages under SaveData\wptmp. Scan both locations. For temporary packages require a portable video manifest, a stable file set, read locks and structural container checks before accepting a digest. A short unknown-size EBML marker could pass a simple length comparison. Reject the sentinel at every width and require a declared file size for ASF. Directly added files still rely on the Windows decoder for playback validation.
- A broken MP4 produced only “Player window lost” in status. The host now identifies video failure and points to Diagnostics. The recorded video error is labeled as historical to avoid attributing stale errors to a new player.
- New per-ID Brightness and Saturation controls default to 100%. Media Foundation still decodes once. D3D11 checks texture, load and render support, then uses one intermediate texture and a precompiled color shader only for adjusted frames. Neutral settings use the original presentation path. The last frame stays visible until a decoded replacement is available.

## Regression checks during development

- Native DX12 tests exercised only the two approved Input Fix builds. At 3840 × 2400 the direction and click probes responded, with Amber pupil radius 11.8 to 5.66 and RedRaptor 13.5 to 6.48. Three Explorer hit tests passed. Fullscreen pause and close-to-tray preserved playback behavior.
- WebView2 checks observed live Fluids properties, persistence and Reset, Glowwood feed and variety callbacks, and ASCII Shark drawing the custom glyph. Migration exercised 51 isolated imports, 43 schemas and 667 values, trust retention and protection of an existing destination.
- Tested MP4 crop at 1.25×, WebM stretch at 1.5×, loop off and replay, pause and resume. Real sliders set WebM to 75/130 and MP4 to 120/40 without changing players. After restart WebM restored 75/130. Reset returned it to 100/100 while MP4 saturation stayed at 40. Across 44 candidate loop windows there were no detected black samples. One neutral WebM change interval reached 133 ms. See the timing report for outliers.
- At 300% scaling the 51-item grid resized from four to two columns. Search, rename, favorite toggles, keyboard navigation, thumbnail rendering and scrolling ran through the grid and scroll scripts. No edge mismatch or thumb jump was observed. Tested removal of inactive and paused items, active WebGL and video, reimport, source preservation and an empty restart.
- Forced image-player termination produced a new PID. Closing the isolated host job cleaned up its child. A corrupt MP4 stopped after four failures and logged 0xc00d3e84. Test coverage includes missing files, invalid paths, archive collisions, links, trust mismatch after modification, locked copies, incomplete files and duplicate packages.
- Reviewed 17 video packages in the live Lively temporary directory read-only. All 10 MP4 and 7 WebM identities were already represented in the library. The owner snapshot comparison covered 67 IDs and 52 settings files. Fixtures and raw logs stay outside the distributions.

## Owner acceptance still needed

Physically try tray right-click, icon selection and dragging, desktop context menus, drag selection, real cursor behavior and Explorer restart. Confirm startup at sign-in, optional shortcuts, audio volume on a clip with sound, multi-monitor changes, other codecs and adapters, and a long unattended run. Automated window messages, shell hit tests and TaskbarCreated simulation cover only part of these paths. Short resource observations cannot exclude long-term leaks. No signing or public release is implied.

The installer is per user. Use Test-Install.ps1 for a redirected clean install and 0.3.2 upgrade check. Keep old versions until acceptance. Validation reports in the release directory record final packaging checks separately.
## 0.4.0-rc.2 - Desktop Z-order repair and owner acceptance (December 25, 2026)

The RC1 failure was reproduced on the raised Windows 11 desktop: the media wallpaper moved above SHELLDLL_DefView after a physical click. Explorer's list view remained visible and the Show desktop icons setting was enabled. RC2 constrains Z-order changes of managed media/image windows to the icon view and adds an event-triggered, no-activation host repair, with the existing periodic host check as fallback. Native player lifecycle, geometry, configuration and input forwarding are unchanged.

Validation: workspace compilation, formatting, all-target Clippy with warnings denied, 10 release unit/regression tests passed; executable metadata, icons and staged SHA-256 hashes checked. Installed per-user RC2 and verified all seven executable/library hashes and both Start/Startup shortcut targets. The original 67 wallpaper IDs, settings and RC1 binaries were preserved. Observed 55 successive comparable live window-layer samples, with zero above-icon samples. The owner physically confirmed desktop clicks and drag selection, observed no black/dead video loop frames during a short spot-check, switched wallpaper types and successfully imported/applied an image. This is a release candidate, not a claim of exhaustive compatibility or long-duration stability.
