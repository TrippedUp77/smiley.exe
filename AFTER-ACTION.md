# Validation history

## 0.4.3 stable release scope

This release promotes the integrated 0.4.3-rc.2 implementation without functional changes. The stable version, release notes, documentation and version-specific test fixtures are updated. The report-layout harness now models the per-starter receipts so that it tests modal visibility independently of starter registration. No new hardware support, performance claim or physical desktop acceptance is implied.

The exact 0.4.3-rc.1 startup function was tested in a separate temporary data profile containing the legacy aggregate flag with no library or individual receipts. It returned success and imported nothing (1 isolated baseline test passed). This confirms a missing-Favorites mechanism; the reported second device's data was not inspected, so its precise cause is not asserted.

The verified original Event Horizon native archive SHA-256 is 85c1c82accfcd6fdefcf4d0e6c2e2100019d63e54b8da1556bb5bf5736d65c8c. Its executable SHA-256 is 4691a7445c9b5d7f8572b855ab8f2788fb076148d01d7cefa0177481650f8494, canonical import ID bc06be80b08b1710498b7e3603bd323abb0165c1520a5b594e3fb04bc128eb02. The companion original dependency notices SHA-256 is 0944937db9056af4cc37e9d0834bf46416351478b4ca79b9580e9cf420c93415. The package contains its original MIT license and procedural renderer, not an audio or video recording.

Isolated starter regressions cover clean and stale-marker-only profiles, existing two-item receipts across an upgrade, missing archive failure and retry, confirmed prior removal/unstar choices, metadata preservation and exact verified import reuse. Portable and installer build manifests include both new release archives with checksum verification. No new live renderer benchmark or second-device test is implied by these checks.


## 0.4.2 reliability scope

Isolated reproductions against the released 0.4.1 baseline identified loss of favorite/name metadata, stale or unreadable wallpaper preferences being overwritten, malformed optional Web controls stopping playback, a missing manifest field making an import inaccessible, a package stranded in an interrupted removal folder, and critical notifications being lost during a native modal dialog. The 0.4.2 changes target those failure paths.

The source includes isolated regressions for metadata merging and read errors, optional control handling, damaged-import visibility and explicit removal/reimport, conservative interrupted-removal recovery, retained modal payloads and pending close/Exit ordering. Journal validation, sidecar collision handling, pending-only renderer retry and playback trust preservation are defensive extensions of those fixes. They do not imply that every possible crash, file-system race, driver, external package or Win32 modal sequence has been tested.

The initial integrated repair build passed independent CLI and paired Web playback checks in an isolated lab. Normal build and packaged integration checks for the final 0.4.2 candidate are separate release gates. The historical benchmark, hardware coverage, multi-monitor, sleep/wake and extended-soak results below are not new 0.4.2 measurements.

## 0.4.1 stable scope

The stable package uses the hardening changes reviewed after RC7. The release checks cover the versioned Windows resources and archive checksums, bundled starter import and retry, setting preservation and host recovery unit cases, stable-release selection, atomic launcher publication, and the isolated packaged startup handoff. Test scripts are provided with the source. The original RC7 results below are historical; the [benchmark measurements](BENCHMARK.md) have not been repeated for stable 0.4.1. Physical hardware, sleep/wake, sign-in, multi-monitor compatibility and extended desktop soak are distinct from these checks.

# RC7 regression pass (historical)

The candidate was developed in a local clone of RC6 (e907f26). See RELIABILITY.md in the source workspace for pre-edit observations and the final validation report beside the packages. This is an unpublished engineering build for owner review. No candidate was installed into the normal profile.

## Reproduction and fixes

- At 300% scaling the two video sliders measured 1179 × 84 pixels. Starting at 100, Right moved them to 101. Clicking 80% then dragging to 20% left both at 101 on RC6. The native trackbar's pointer handling was independent of the custom painted rail. On RC7 one geometry calculation drives painting and hit testing. Inputs use signed client coordinates. Capture lasts only through the drag and ends on cancellation. Keyboard handling remains native. Old notifications are filtered by control handle.
- Rapid input exposed a second bug. A failed preference replacement raised an error dialog and the in-memory value advanced before persistence succeeded. The revised control limits preview writes, sends the release position, restores the prior value after errors and retries short Windows access or sharing failures on a bounded timer.
- A synchronous left-button release never reached the RC6 outer message loop. The host now queues tray callbacks from its window procedure for handling in the main loop. Explorer registration uses a bounded retry. The native menu and shutdown confirmation remain in place.
- The updater previously required manual installation and could publish the version pointer before a shortcut error. RC7 stages verified bytes during silent checks. After both roles exit, a normal launch uses a shared lock, fresh official metadata and a file held against changes. Setup stages side by side. A single atomic pointer switch routes permanent launchers to the new version. A failed spawn restores the old pointer. A slow check defers the upgrade. No new service is installed.

## Regression scope

Development checks exercised the two authorized native eye wallpapers, live Fluids settings, display scaling at 300%, 51-item grid reflow, keyboard navigation, search, favorite and rename persistence, scroll reversal and edges, shutdown cancellation and cleanup. Test notifications simulate taskbar recreation and suspend/resume. The lower DPI checks use resized real controls and unit tests. Hardware transitions, a full sign-in and different physical display scales require owner review.