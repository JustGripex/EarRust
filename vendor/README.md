# Vendored crates

Code of others, kept here because it is changed. It is not part of the workspace: `cargo fmt`,
Clippy and the tests of the workspace leave it alone. `[patch.crates-io]` in the root `Cargo.toml`
puts it in the place of the published crate.

## gpui_platform_windows

|          |                                                                                        |
| -------- | -------------------------------------------------------------------------------------- |
| Crate    | [`gpui_platform_windows`](https://crates.io/crates/gpui_platform_windows) 0.3.0        |
| Checksum | SHA-256 `95287a8a84146797f782a341fabb59650cb433cb24c5b02711406c3a5b30b700` (crates.io) |
| Source   | <https://github.com/zed-industries/gpui>, commit `531fd5df`                            |
| Licence  | Apache-2.0, see [`LICENSE-APACHE`](gpui_platform_windows/LICENSE-APACHE)               |

**This is a modified version.** The published crate wakes up with every refresh of the display and
makes every window paint, even if nothing has changed, which keeps `dwm.exe` busy as well. With the
change a window is asked for a frame only while GPUI wants one, and the thread that waits for the
display sleeps when no window does. It looks for lost graphics devices every 500 ms while it sleeps.

The change has been made by the GPUI project itself, but it is not in a release yet:

- [#358](https://github.com/zed-industries/gpui/pull/358), commit `4ddd94c8`: stop invalidating
  windows that cannot be presented
- [#711](https://github.com/zed-industries/gpui/pull/711), commit `284ddd39`: park the vsync worker
  when all windows are minimized or hidden
- [#757](https://github.com/zed-industries/gpui/pull/757), commit `b2d67705`: invalidate visible
  windows only when GPUI requests a frame

Changed files, each with a notice in its first line: `direct_manipulation.rs`, `events.rs`,
`gpui_platform_windows.rs`, `platform.rs`, `vsync.rs` and `window.rs` in
[`src`](gpui_platform_windows/src). `vsync_worker.rs` is new and comes from #711.

### Where it differs from GPUI

- `vsync_worker.rs`: after a pause the first frame waits for the vsync too, instead of being drawn
  at once. Otherwise requests a few milliseconds apart get a frame each
  ([#1000](https://github.com/zed-industries/gpui/issues/1000), open). One test expects this now.
- `vsync.rs`: `DwmFlush` returns at once if a refresh has passed since the last call, which is the
  rule after a pause. GPUI takes that for a sleeping monitor and waits for a whole refresh on top,
  out of step with the display. Here it is called once more instead, which does wait for the vsync.
  To tell the two apart it has to know the refresh interval, so it reads that again on such a
  return, and not only when the thread starts.
- 0.3.0 has no window registry. What #711 and #757 do in `window/registry.rs` is the function
  `request_frames` in `platform.rs`, and the state that belongs to it is in `TrackedWindow`.
- 0.3.0 starts the thread with `std::thread`, and `draw` returns nothing.
- #757 also adds a line to `gpui` itself, which asks for another frame if one is requested while
  GPUI is drawing already. `gpui` is not vendored: GPUI asks for a frame at the end of every update
  while a window is dirty or has something to present, and that includes the update the interrupted
  drawing belongs to. It does not include a forced redraw of one window that is put off because
  another one is being drawn, which takes a lost graphics device and two windows in one process.
  Such a redraw waits for whatever asks for the next frame. EarRust opens one window per process.
- The tests of #711 and #757 that open windows need helpers 0.3.0 does not have, so they are left
  out, and with them `VsyncWorker::woken_by`. The tests of `vsync_worker.rs` are here.

### When GPUI is upgraded

If the new version of `gpui_platform_windows` contains the three changes, delete this folder, the
`[patch.crates-io]` section and `exclude` in the root `Cargo.toml` and the rule in
`.gitattributes`. Look at the first two differences above first: check whether #1000 is solved, and
measure how EarRust does with an open flyout and no sound.

Otherwise:

1. Replace `gpui_platform_windows` with the unmodified files of the new crate and commit that alone.
   `.gitattributes` keeps Git from changing the line ends.
2. Apply the change again: `git log -- vendor/gpui_platform_windows` shows the commit after the
   unmodified files. Keep the notices in the changed files.
3. Update this file and run `cargo check`, so that `Cargo.lock` follows.

`cargo` warns that the patch was not used if the versions no longer match.

The tests of the two files with most of the change. `cargo test --workspace` leaves them out, so both
workflows run this in a step of its own. From the root of the repository:

```powershell
cargo test --locked --manifest-path vendor/gpui_platform_windows/Cargo.toml --target-dir target/vendor --lib vsync
```
