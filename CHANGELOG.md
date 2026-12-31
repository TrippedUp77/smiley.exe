# Smiley release notes

## 0.4.7 (stable: confirmed shutdown and playback refresh reliability)

- Confirmed **SHUTDOWN** now verifies the matching wallpaper host executable and waits for that exact process to exit before closing the library. The operation is asynchronous; an early close request cannot report shutdown prematurely.
- If the host does not finish within 15 seconds or its identity cannot be verified, Smiley keeps the manager available and reports how to retry. The manager does not forcibly terminate the host or send a shutdown to a mismatched executable.
- Background settings changes and a failed removal rollback now refresh only a running host. They cannot inadvertently restart wallpaper playback when a host has just exited; Apply and Resume retain their intentional behavior.
- The existing appearance settings, resize/preview layout, thumbnail cache, imports, bundled Favorites, playback, data and public update channel are unchanged.

## 0.4.6 (stable: thumbnail cache efficiency)

- Retain enough decoded library thumbnails for a full dense grid repaint, including a partial scroll row and the selected wallpaper inspector. This avoids repeated thumbnail decoding when the old fixed 24-entry cache was too small.
- Keep the least-recently-used cache bounded between 24 and 64 entries, and shrink it when the library layout gets smaller. Thumbnail dimensions, drawing, playback, wallpaper data and trust behavior are unchanged.

## 0.4.5 (stable: resize redraw hotfix)

- Prevent stale pixels or clipped labels on Add File, Add Folder and other library controls after resizing or restoring/maximizing. Move controls without copying their old pixels, then redraw all controls at their final positions.
- The v0.4.4 full-image preview fit and compact inspector remain unchanged.

## 0.4.4 (stable: responsive selected wallpaper preview)

- Preserve the full thumbnail aspect ratio in the Selected Wallpaper inspector; letterbox instead of crop. Grid thumbnails retain their previous crop-to-fill appearance.
- Reflow the inspector at shorter window heights, including high-DPI 16:10 screens and restored windows. The footer continues to show actual playback; all inspector actions remain available.

## 0.4.3 (stable: native library refresh and bundled Favorites)

- BlackHole Spectacle joins DinoEye Amber and Red Iris Raptor in the optional bundled native DX12 Favorites. The exact Event Horizon v1.0.0 release ZIP and its original third-party notices are included; choose Apply and review the normal trust prompt to play.
- Starter registration now checks individual completion receipts rather than the historical aggregate flag. This repairs a reproduced marker-only profile in which the earlier manager skipped all missing Favorites.
- Previously registered unstarred or deleted copies remain unchanged. Matching verified imports are reused, existing aliases and unknown fields stay intact, and one failed archive or damaged tag does not block other starters. Reopen the library to retry. Copies with an explicit manual unstar of BlackHole Spectacle remain unstarred.
- No automatic playback or trust is granted.
- Keep the selected inspector controls hidden while a report or rename dialog is open, including during resize.
- Preserve the pending playback confirmation across renderer-start retries. Confirm genuinely new playback once, preserve malformed or locked history, and record initial actual playback silently.

- Explore Favorites, recently used wallpapers and type filters. Choose Grid or Compact and collapse the Explorer for more room.
- Pick one of six library backgrounds in Settings. Plain OLED is the default. Self-Writing respects reduced motion.
- Sound FX plays Terminal Confirm on a new confirmed playback. It starts off for existing libraries and on for new users. Change it in Settings or the footer.
- Library preferences stay on this PC.

## 0.4.2 (stable: library recovery and control reliability)

- Favorites and display-name edits now merge the latest tag metadata. Unreadable or malformed metadata is left intact, and unknown fields are preserved.
- Wallpaper preferences no longer overwrite unreadable preference files or replace unrelated changes from another editor. A healthy renderer retains its last accepted values during a transient read failure, with a bounded retry while recovery is needed.
- Invalid optional Web controls no longer prevent an otherwise valid local wallpaper from playing. Smiley reports the unavailable controls through Diagnostics; no new wallpaper APIs or codecs are implied.
- Damaged imports with missing or invalid manifests or entry points stay visible in the library and Diagnostics. Remove a damaged copy only after confirming its exact ID, then import the original again. Existing data is never silently overwritten.
- Interrupted removals now retain a recovery record before files move. Startup can restore a verified incomplete removal into missing destinations without selecting or trusting it. Older ambiguous stages, collisions and remnants of committed deletions are retained for manual review. Exit the tray host first if recovery is deferred.
- Critical Apply, update and tray/close notifications are retained while a native modal dialog temporarily owns the interface. Closing the manager waits for outstanding library work; an Exit request still requires confirmation.
- These changes address reproduced metadata corruption, inaccessible packages, invalid Web controls, an interrupted removal and lost modal notifications. The recovery and retry paths are intentionally conservative. Bundled Raptor Favorites, the original trust policy, side-by-side readiness-based updates and normal idle behavior remain unchanged.

## 0.4.1 (stable: Raptor Favorites and reliability)

- Amber Raptor (DinoEye Amber) and Red Iris Raptor are included in Favorites on first library launch. Both use the original Rust/DX12 Input Fix release. No download, auto-play or automatic trust grant.
- Existing verified copies are reused; your current selection and settings stay intact. One damaged ZIP no longer blocks the other. Invalid favorite metadata is preserved and retried instead of being marked complete. Unstar or delete after the first successful registration to keep the change.
- Import warnings now appear inside the library, so tray requests during startup can still reach the manager.
- Applying wallpapers and changing policy no longer default or overwrite unrelated unreadable settings. The host retries failed settings reads with bounded backoff and does not acknowledge an unread selection.
- Pointer input is only enabled for an active, placed interactive wallpaper; images and videos no longer receive unnecessary pointer events.
- For updates initiated by this version, the old version remains selected until the replacement roles signal readiness. Failure before activation retains the prior version.
- Installer launchers are verified before publication, so an interrupted first installation cannot leave a partial launcher blocking retry. Stable release checks no longer miss a stable update hidden by a page of prereleases.
- Includes RC7's permanent shortcuts, hourly updates and slider/tray reliability changes. The installer is unsigned. First-time starter registration can star an existing unstarred copy, and earlier deletion history may not be available. Update activation from older RCs still uses their existing protocol.

## 0.4.1-rc.7 (startup updates and control reliability)

- Installed copies silently download eligible releases during hourly checks. The next normal start with both manager and host closed rechecks GitHub and verifies the installer before switching versions. Offline or failed verification keeps the previous version active.
- Single-click the tray icon to open or restore Smiley. Right-click for Open, Pause or Resume, and Exit. Tray registration retries briefly while Explorer starts.
- Click or drag the painted slider rail in Customize. Keyboard steps still work. Temporary preference write failures retry automatically.
- Previous versions and permanent launchers remain available. This candidate is unsigned.

## 0.4.1-rc.6 (wallpaper status reliability)

- Retry transient wallpaper status write failures with bounded backoff rather than leaving the library stuck on an outdated status.
- Notify the manager only after a successful atomic status write; the latest desired status supersedes any older pending one.
- Healthy idle operation adds no polling or background service. Wallpaper rendering, playback, XD feedback, update checks and permanent shortcuts are unchanged.
- Validation: native file-lock reproduction on RC5 and recovery on the isolated candidate, with status retry and XD regression tests. Extended desktop soak remains separate.

## 0.4.1-rc.5 (wallpaper switch feedback)

- Restore the XD mascot reaction after a confirmed wallpaper switch even when a validated selection is deliberately deferred by Pause when covered, Stop player when covered or manual pause.
- The host distinguishes an accepted deferred selection from confirmed playing status; deferred acknowledgement does not launch the player or imply a successful renderer start. Playback error and paused status remain accurate.
- Duplicate applies, stale or repeated acknowledgements, failed validation and tampered packages do not trigger extra celebrations. The existing animation duration, reduced-motion behavior and idle polling are unchanged.
- Validation: isolated native host tests reproduced missing paused acknowledgements on RC4 and confirmed the fix. Actual manager icon sampling verified both deferred and playing reactions and return to the resting logo. Physical desktop acceptance remains separate.

## 0.4.1-rc.4 (lifecycle reliability and release notes)

- Keep the last accepted wallpaper selection and pause state when a settings reload fails, rather than treating the error as an empty selection.
- Ignore cancelled Windows shutdown/session-end messages; an actual shutdown and explicit exit retain normal behavior.
- Do not acknowledge a failed wallpaper apply as a successful selection.
- A native, dismissible What's New screen appears on the first normal library launch of each release with its version's notes; dismissal is remembered separately from wallpaper settings. Silent updater checks never show it.
- RC3's permanent shortcut targets and hourly quiet update checks remain unchanged; no extra background polling.
- Validation: 36 off-screen video/HTML pause-resume cycles passed on RC3; two baseline lifecycle defects reproduced and corrected in the isolated candidate. Physical sleep/wake and extended desktop soak remain future validation.

## 0.4.1-rc.3 (permanent shortcut candidate)

- Permanent, short-lived manager and host launchers resolve a version pointer. Stable paths and stable Windows application identity eliminate re-creating new pins and shortcuts on every update.
- Migrate recognized legacy Smiley links in standard Start, Desktop, Startup and TaskBar folders while preserving custom arguments, icons, labels and working directories. Unrelated shortcuts and taskbar registry left alone.
- Existing stable launcher files and link bytes remain unchanged on later updates. Old binaries preserved; explicit --run-this-version rollback opt-out.

## 0.4.1-rc.2 (silent hourly update candidate)

- One silent metadata check per hour across the installed manager and tray host; a shared timestamp and mutex prevent duplicate requests, including failed checks.
- No popup, notification, automatic installer download or extra resident service. Only the existing manager briefly runs in check-only mode when the tray host needs a check.
- Cached offers are validated against the current version and rechecked against GitHub before an explicitly approved download.

## 0.4.1-rc.1 (local updater candidate)

- Native one-shot Check for updates control. Checks official GitHub releases when an installed manager opens; no host networking, scheduled service, telemetry, or periodic polling.
- Stable installs only offer stable releases; RC installs can receive newer release candidates and stable builds. The current or older version is never installed.
- Fetches the selected release installer over HTTPS; requires GitHub's SHA-256 digest and exact file length. Verifies before showing Install update, and again before launch. No unsigned downloaded program is executed silently; user confirms the download and installation separately.
- Stops the wallpaper host gracefully, waits for its process to exit, installs into the existing versioned directory scheme, and relaunches after successful setup. Previous program binaries and library remain intact.
- Windows resource version is now derived from Cargo metadata; release validation rejects mislabeled binaries.
- No public release or installation on the real user profile.

## 0.4.0-rc.2 - Desktop Z-order repair

- Prevent internally managed media windows from moving above Explorer's raised-desktop icon view; restore misplaced wallpaper siblings via reorder events and existing host checks, without activating windows or changing geometry.

## 0.4.0-rc.1 · Owner validation

- Added Brightness and Saturation for native videos. Existing profiles open at neutral levels. The GPU processes only new frames when adjustments are enabled.
- Fixed tray Exit bypassing shutdown confirmation. Open Smiley restores the library, including after minimize. Pause and Resume use the host's existing state.
- Fixed discovery of Lively video packages under SaveData\wptmp, including libraries with an empty wallpapers folder. Skip incomplete video imports and deduplicate by package identity.
- Added a standalone per-user installer alongside the portable and source archives. Exit older versions before upgrading. Existing data remains in place.
- Fixed upgrades leaving launch-at-login and desktop shortcuts on the previous version. Setup updates matching installed shortcuts and leaves absent options disabled.
- Video player failures now direct users to Diagnostics, which includes the last recorded video error.

## 0.3.2

- Kept the last frame visible during Media Foundation loop transitions.
