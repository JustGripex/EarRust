<!-- Fill in every section. If one does not apply, write "Not applicable" and one reason; do not delete it.
     The rules behind this form: https://github.com/JustGripex/EarRust/blob/main/CONTRIBUTING.md -->

## What changes for the user, and why

<!-- What is different when using EarRust, not a list of files. For an internal change, what it is good for. -->

Issue: <!-- #123, or "none" -->

## Checks

Commit they ran on: <!-- the last one of this branch -->

| Check | Result |
| --- | --- |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | <!-- passed / failed / not run, and why --> |
| `cargo test --workspace --locked` | <!-- totals here, each crate below --> |
| `cargo fmt -p earrust-app -- --check` and `-p earrust-update` | |
| Tests in `vendor/` (if it, or the timing of frames, changed) | |
| Static release build and its checks (if the build, dependencies, the updater, the setup or the start changed) | |

<details><summary>Test results per crate</summary>

```text
crate: passed / failed / ignored
```

</details>

## Tried in the running app

<!-- What you did and what you saw, with which flags (such as --demo).
     Windows version and build, display scale, theme. -->

## Not tested or not verified

<!-- Required. Other languages, scales, refresh rates, real devices, ... "Nothing" needs an explanation. -->

## Risks

<!-- What could go wrong, and what a reviewer should look at hardest. -->

Touches [What must never change](https://github.com/JustGripex/EarRust/blob/main/docs/RELEASING.md#what-must-never-change): <!-- no / yes: what, and the issue in which the owner agreed -->

New or changed dependencies: <!-- none / which, why, licence, size of the exe before and after -->

## Pictures and texts

<!-- For visible changes, from --demo, never with real device names. Add rows for text scale 2 if texts or
     the layout change, and a GIF or video for motion. -->

| | Before | After |
| --- | --- | --- |
| Light | | |
| Dark | | |

Texts: <!-- none / in all 14 languages; which are machine-translated; how you checked that they fit at text scale 2 -->

Documents: <!-- which were updated, and which readme languages are still open -->

## Performance

<!-- For the flyout's frames, the meters, the spectrum, the tray or the start: before and after in percent of
     one core, seconds, rounds, load of the computer, and the value with the flyout closed. -->

## AI assistance

<!-- "None", or fill this in. Example: https://github.com/JustGripex/EarRust/blob/main/CONTRIBUTING.md#ai-assisted-work -->

| Tool and model | Effort or mode | Role |
| --- | --- | --- |
| | | |

- Read by a human:
- Tried by a human:
- Reported by the agent, not verified by anybody:

## Review before this pull request

<!-- Who read the diff without having written it, what they found and what became of it. Required for work
     written by agents; otherwise "Not applicable". -->
