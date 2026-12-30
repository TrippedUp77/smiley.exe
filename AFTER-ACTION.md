# Validation history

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