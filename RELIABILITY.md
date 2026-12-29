# RC7 reliability work

## RC6 reproduction before edits

The installed 0.4.1-rc.6 binaries were copied to an isolated lab. Source baseline e907f26. On 288 DPI Windows, the real Customize trackbars measured 1179 × 84 pixels. Posted right-arrow changed both saturation and brightness from 100 to 101. A press and release on the painted rail at 80% then a drag to 20% both left 101 in the control, player and preferences. Test-VideoPanel previously sent TBM_SETPOS, bypassing pointer handling. The skin draws a centered thumb and rail while the unmodified native trackbar uses its own geometry, page steps and hit testing. Only the native thumb begins a native drag.

A sent WM_LBUTTONUP tray callback failed to open the library. Posted double click worked. RC6 only switches on queued callbacks in the outer event loop. Synchronously delivered callbacks go through the window procedure instead. The existing test posts messages, bypassing this difference.

The updater has no persisted verified installer or cold-start handoff. Setup flips its version pointer before the last fallible shortcut operation. A later failure can leave the selection changed.
