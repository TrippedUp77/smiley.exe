# Smiley release notes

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
