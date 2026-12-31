# smiley.exe

**Because it makes you smile.**

Windows 11 x64 · 0.4.7 stable release · Native Rust and Win32

A lightweight, retro-styled wallpaper engine written in native Rust for Windows 11. The library and host use Win32; native executable wallpapers, still images and video do not require a browser engine. Compatible HTML/WebGL packages use WebView2 only when needed.

**Trust & transparency:** [Privacy policy](PRIVACY.md) | [Security policy and private vulnerability reporting](SECURITY.md)

## Download Smiley for Windows

**[DOWNLOAD SMILEY — Windows installer (.exe)](https://github.com/TrippedUp77/smiley.exe/releases/latest/download/SmileySetup.exe)** — recommended for normal installation.

**[Download portable ZIP (.zip)](https://github.com/TrippedUp77/smiley.exe/releases/latest/download/Smiley-win64.zip)** — extract all files and run `Smiley.exe`.

[View release page and all assets](https://github.com/TrippedUp77/smiley.exe/releases/latest) · [Release notes](CHANGELOG.md)

These two download links go directly to the latest stable release files, not to the release page. Smiley is unsigned; only run files from the official repository.

## Bundled Favorites

The 0.4.7 stable release includes both [DinoEye v0.2.1 Input Fix ZIPs](https://github.com/TrippedUp77/DinoEye-Wallpapers/releases/tag/v0.2.1-native-inputfix) and the original [BlackHole Spectacle v1.0.0 native DX12 ZIP](https://github.com/TrippedUp77/BlackHole_Spectacle/releases/tag/v1.0.0), with their original licenses and notices. Keep all three wallpaper ZIPs next to Smiley.exe and retain EventHorizon-Third-Party-Notices.zip. On a new normal library launch Favorites gains **DinoEye Amber** (Amber Raptor), **Red Iris Raptor**, and **BlackHole Spectacle**. No download is needed. Choose Apply and review the normal trust prompt to play.

Matching verified copies are reused without changing their original package bytes. The default title for a newly registered Event Horizon copy is BlackHole Spectacle; existing aliases and an explicit manual unstar are retained. Each starter has its own completion receipt. A damaged archive or metadata file is reported without blocking the others; reopen the library after resolving it. An old aggregate flag on its own does not skip missing registrations. Once a starter has a valid individual receipt, removing or unstarring it persists across later launches and rollbacks. A copied individual receipt is indistinguishable from a deliberate prior deletion; it is never reset automatically. To restore a removed copy, explicitly import the original ZIP again and star it yourself. The previous version can read the same library entries.

## Install and play

1. Exit any older Smiley host first. Run the standalone **SmileySetup.exe** or extract all of Smiley-win64.zip and run the setup inside it. The unsigned per-user installer puts the app under `%LOCALAPPDATA%\Programs\Smiley\0.4.7` and creates a permanent launcher. Existing recognized Smiley shortcuts migrate to the permanent path. Portable and installed copies share the same user data by default. For portable use, run **Smiley.exe** in the extracted folder. Keep the other files beside it.
2. Open **Smiley** from Start. The first normal library launch of this release displays local patch notes; choose Dismiss (or Esc) to continue. If an import or recovery report needs attention, it is shown first. Smiley remembers dismissal for this version. With no existing Smiley data folder, Setup or first GUI launch checks for a Stillwater library, stages a copy, verifies each package and commits the copy only if the destination is still absent. Both versions use their own data. An existing Smiley folder is always retained. Close the older host before playing here so only one engine receives input.
3. To add content, use **Import Lively library**, **Add folder** or **Add file**. You can also drop files onto the library. Review the preview, then choose **Copy to library**. Import keeps source files in place and launches nothing. Use **Diagnostics** for the latest report.
4. Select a card and display, then choose **Apply wallpaper**. Check the full path, arguments and fingerprint before trusting a web or native package. Native programs run with your user permissions. Only approve sources you trust. Files are checked again on launch.
5. Select **Customize** for a wallpaper that exposes controls. Changes save automatically for that package. Active players receive them immediately. Use **Reset to defaults** to apply the packaged defaults. Buttons send one-time actions while playing. Video Brightness and Saturation range from 0 to 200%. Both start at 100%. Video speed and volume depend on what Windows detects after first playback. Reopen Customize to see the detected capabilities.
6. Closing the library leaves playback running. Click the tray smiley to reopen the library. Right-click the tray smiley for **Open Smiley**, **Pause** or **Resume**, and **Exit**. Exit uses the same prompt as SHUTDOWN. **SHUTDOWN** opens a confirmation with Cancel focused. Confirming requests graceful shutdown of the matching wallpaper host and keeps the manager open until that host process exits. If the host cannot be verified or does not exit within 15 seconds, the manager reports the problem and allows another attempt rather than falsely reporting shutdown or forcibly terminating the host. Windows stays running. **Resume** can restart the saved selection when the host is offline.

## Find and organize

The Selected Wallpaper inspector preserves the complete thumbnail and adapts to shorter windows without removing its controls.

Use **Ctrl+F** to search display names, **Esc** to clear, and **Enter** from search to focus the grid. **All** and **Favorites** combine with search. The yellow star toggles a favorite. Arrow keys, Page Up, Page Down, Home and End navigate tiles. In the grid **Space** toggles the star, **F2** renames, **Enter** applies and **Delete** asks before removal. Double-clicking a tile applies it.

The library keeps a bounded least-recently-used thumbnail cache sized for the visible card rows and inspector preview (24–64 entries). Dense views can reuse decoded thumbnails instead of loading them again on each repaint. The cache shrinks with smaller layouts.

The library scrolls smoothly with the mouse wheel and supports smaller wheel deltas. Drag the scrollbar from any point on its thumb. Windows reduced motion disables the glide.

Names and favorites are stored together in a separate `tag-<package ID>.json` file. **Original name** clears the override. The trust prompt always identifies the original package. Replacing an import with a different package digest gives it a different identity.

The logo greets you while the library is already interactive. Press a key or click to skip. The XD reaction follows a confirmed switch, including a validated selection deferred by a deliberate pause. A deferred selection remains paused and is not a claim that the renderer has started; duplicate or failed applies do not trigger another reaction. Windows reduced-motion settings suppress boot motion and the hop.

## Remove a wallpaper

Select the card and choose **Delete…** above Pause and Resume. Check the title, type and short ID in the confirmation. **No** is the default and cancels the operation.

**Yes** permanently removes the Smiley import, its copied custom settings, Smiley overrides, detected video capabilities, browser profile, display name, favorite and trust entry. Original Lively files and source packages are left in place. Reimporting creates a fresh entry and can copy the source's own settings again.

Removing a playing or paused wallpaper first stops its player. The host stays available in the tray. Choose **Apply wallpaper** to start another card. Removing a different wallpaper keeps the current player. If Windows holds files open, close the application using them and retry. When upgrading from a prior version, exit the older tray host before using the new library.

If an imported package’s manifest or entry point becomes unreadable, the library shows a **Damaged import** card instead of hiding it. Playback and customization are unavailable for that card. Open **Diagnostics** for the full ID and the error, then select the damaged card in **All** and choose **Delete.** only if you want to remove the imported copy. You can then import the unchanged original again. Damaged copies are not overwritten or automatically deleted. The same explicit removal is available in the CLI as `smileyctl remove ID --confirm-remove-import`. Unsafe or locked paths still fail safely.

If Smiley was interrupted during removal, the next normal library open checks for incomplete transactions once, before populating the grid. It restores a verified staged package and its identified data only into missing destinations, without selecting it or granting trust. For older unlabelled removal folders, only an intact package with a matching sidecar still in its original location is restored automatically. Exit the tray host first to allow recovery; view **Diagnostics** for the result, or run `smileyctl recover-removals --restore-safe`. Mismatched packages, ambiguous older numbered data, existing destinations, links, locked paths, and remnants of a committed deletion are retained for manual review instead of overwritten or purged.

## Settings

- Select one display. A changed display or wallpaper restarts the player when needed. Changing settings refreshes only an existing host; it does not unexpectedly restart a host that has just stopped.
- Choose pause, keep playing or stop when other windows cover the desktop. Pause hides the player. Stop releases it and starts a new instance on resume. Use stop for applications that keep rendering while hidden.
- Fullscreen overrides use a borderless foreground window that fills the selected display. Lock, sleep, display-off and manual pause still take priority.
- Choose desktop movement plus supported left-clicks, movement only or disabled. **Limit pointer updates** increases the minimum interval between forwarded movements from 8 to 33 ms.
- **Launch at login** adds a per-user Startup shortcut for the host. **Desktop shortcut** opens the library. Both are optional and prompt before a change.

## Data and rollback

Smiley saves its own copies, app preferences, per-package overrides, trust list and web profiles in `%LOCALAPPDATA%\Smiley`. An inaccessible or invalid settings file is reported, rather than silently replaced with default preferences. The host retries temporary read failures using bounded delays. Healthy idle operation adds no new polling service. For rollback, disable any optional shortcuts you enabled, exit Smiley and reopen the older manager. The original Stillwater library and Lively installation remain available. For manual removal, delete only the Smiley Start shortcut and installed program folder after exit. Keep the separate data folder to retain your library.

## Runtime and diagnosis

| Component | Role |
|---|---|
| Smiley.exe | Win32 library, previews, Customize and Settings |
| smiley-host.exe | Tray, Explorer attachment, player lifetime, coverage, power and input |
| smileyctl.exe | Commands and diagnostics. Run without arguments for help |
| smiley-image.exe | GDI+ still image player |
| smiley-video.exe | Windows Media Foundation video player |
| smiley-web.exe and WebView2Loader.dll | Local HTML and WebGL only. Requires an installed Edge WebView2 Runtime |

Use `smileyctl list`, `smileyctl status` and `smileyctl desktop` for IDs, host state and Explorer order. Use `smileyctl props ID`, `set ID KEY JSON`, `press ID KEY` and `reset ID` for property inspection and changes. The CLI writes to the same data as the GUI. With the host stopped, removing a fingerprint from the trusted array in settings.json revokes its approval.

Read [Compatibility and inventory](COMPATIBILITY.md) and [Validation](AFTER-ACTION.md) for tested behavior and limits.

## Build from source

The tested configuration was Rust 1.100.1 x86_64-pc-windows-gnu, with the GNU compiler distributed in Rust and the 64-bit assembler, dlltool and windres from w64devkit 2.12.1. Run in PowerShell 7 on x64 Windows. On this machine the local toolchain is already available under .tools and Build.ps1 loads dev.ps1. For a clean checkout with rustup and 7-Zip installed, use the following in the workspace. These commands change PATH only in the current shell.

```powershell
rustup toolchain install 1.100.1-x86_64-pc-windows-gnu --profile minimal --component rustfmt,clippy
$env:RUSTUP_TOOLCHAIN='1.100.1-x86_64-pc-windows-gnu'
New-Item -Type Directory -Force .tools | Out-Null
curl.exe -fLsS https://github.com/skeeto/w64devkit/releases/download/v2.12.1/w64devkit-x64-2.12.1.7z.exe -o .tools\kit.7z.exe
if ((Get-FileHash .tools\kit.7z.exe).Hash -ne '4b83a2d99084cd47a63d7845cfcf6cb21423a2b941ef59f7b17d152d82e3333a'){ throw 'Checksum mismatch' }
& 'C:\Program Files\7-Zip\7z.exe' e .tools\kit.7z.exe '-o.tools\bin' w64devkit/bin/as.exe w64devkit/bin/dlltool.exe w64devkit/bin/windres.exe
$sysroot=rustc --print sysroot
$env:Path="$PWD\.tools\bin;$sysroot\lib\rustlib\x86_64-pc-windows-gnu\bin\self-contained;$env:Path"
cargo fetch --locked
.\Build.ps1 -Offline
```

Build outputs are under `dist\0.4.7`. Integration scripts need local fixtures and an interactive Windows desktop. Build.ps1 runs formatting, Clippy, release library/host tests and manager/installer tests, builds the eight executables and packages the loader, icon, notices, checksums, documentation and source. The release archives contain the two official DinoEye Input Fix packages, the exact native Event Horizon release ZIP, and its companion license notices. User profiles, traces and toolchain files are excluded. The original icon renderer is in assets/icon.rs. Windows resources use assets/Smiley.ico and assets/resources.rs.


## Updating Smiley

Installed copies check silently at startup and hourly while running. Manager and host share one check timestamp and lock. A silent check can download an eligible official installer and verify its length and SHA-256 in the background. Stable builds accept stable releases and use GitHub's stable-release endpoint rather than relying on a short list that can be filled by prereleases. Release candidates also accept newer RCs. Existing installed users can move to v0.4.7 through the existing updater or install it manually after exiting the host.

Automatic installation occurs only on a normal launch after the manager and host have both exited. Closing just the library leaves the host running. Smiley requests current GitHub release metadata again for a pending installer. It allows 2.5 seconds for that confirmation. Slow or offline connections keep the current version active. Verified updates install in a separate folder. The existing permanent launchers and links remain in place. When updating from 0.4.1 or later, replacement roles must signal readiness before the active version pointer changes; a failed trial retains the old selection. Updates initiated by RC7 or earlier retain the older updater's guarantees until a version with readiness-based activation is installed. The first normal manager launch shows the new version's notes until dismissed. Automatic failures are recorded in update-error.txt in the data folder.

You can still use **Check for updates** and confirm an immediate installation manually. That path deliberately shuts down playback and restores it after the update. Portable and isolated copies skip automatic updates. RC6 needs its existing manual upgrade once to receive the new behavior. HTTPS and checksums provide integrity checks. The installer is unsigned.

## Permanent shortcuts and taskbar pins

Pin Smiley from the Start menu or use the permanent Smiley.exe launcher at %LOCALAPPDATA%\\Programs\\Smiley\\Smiley.exe. The corresponding startup launcher is smiley-host.exe in the same folder. They immediately launch the version selected by an atomic current-version pointer, then exit. The Shell identity and relaunch target are stable across updates. Recognizable legacy links in the standard Start Menu, Desktop, Startup and TaskBar shortcut locations are migrated without changing custom arguments or unrelated shortcuts. Existing old-version direct links outside those locations remain usable; retarget them once to the permanent launcher if they predate the forwarding-enabled release. Windows Explorer's taskbar cache is not rewritten or reset. To run a retained version explicitly, launch its versioned Smiley.exe --run-this-version; this opt-out is inherited by its child host. Close the current Smiley instance before rollback.
