# Contributing to EarRust

Thank you for helping. This page says what a change has to bring along so that somebody who was not
there can judge it. [AGENTS.md](AGENTS.md) is the other half: a map of the code, how commits are
written, and how to run EarRust without touching your real sound settings. It holds for people as much
as for AI agents; please read [Safety on this computer](AGENTS.md#safety-on-this-computer) before you
start the app.

## Before you start

- **Discuss larger changes in an issue first**: a new feature, a new setting, a different look. It
  saves you work on something that does not fit.
- **Ask before touching [what must never change](docs/RELEASING.md#what-must-never-change).** Installed
  copies only know the rules they were built with, so a new name can cut them off from updates for good.
  That covers the names of the release files (`earrust.exe`, `EarRustSetup.exe`) and of the files next to
  the program, settings keys, registry values, flags of the setup, exit codes and the update protocol.
  Such a change needs the owner's explicit agreement in an issue before the pull request.
- **One topic per pull request.** Send unrelated clean-ups separately: they hide the real change.
- **English is preferred** in issues and pull requests, Turkish is welcome.

## Checks

Run all of these on the last commit of your branch, from the root of the repository, and paste the
real results into the pull request. "CI will tell" is not a test report: CI checks neither the
formatting nor the static build of a pull request, and it never opens the app.

```powershell
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo fmt -p earrust-app -- --check
cargo fmt -p earrust-update -- --check
```

Give passed, failed and ignored tests for each crate, and the commit they ran on. If a check fails or
you could not run it, say so and why. That is fine; leaving it out is not. Ignored tests need audio
hardware, the internet or a lot of time: run those that belong to your change and say which.

**If you changed `vendor/`, or how frames are requested or timed**, also run the tests of the changed
GPUI backend. It is outside the workspace, so the commands above skip it:

```powershell
cargo test --locked --manifest-path vendor/gpui_platform_windows/Cargo.toml --target-dir target/vendor --lib vsync
```

**If you changed the build, dependencies, the updater, the setup or how the app starts**, also build
what a release ships, with the C runtime linked in:

```powershell
$env:RUSTFLAGS = '-C target-feature=+crt-static'
cargo build --release --locked -p earrust-app --target-dir target/static
Remove-Item Env:RUSTFLAGS
```

Then check `target\static\release\earrust.exe` like these steps of
[release.yml](.github/workflows/release.yml): *Check the size* (at most 32 MiB), *Check the embedded
version* (`ProductVersion` is the version in `Cargo.toml`) and *Check the DLLs it needs* (`dumpbin`: no
Visual C++ runtime, four DLLs delay-loaded, load flag `0800`). For the setup, also install and uninstall
[in a sandbox](docs/RELEASING.md#trying-a-release-first).

### Formatting

Only `earrust-app` and `earrust-update` follow rustfmt; format only the files you changed there. **Never
run `cargo fmt` without `-p`, or on another crate**: it would rewrite large parts that nobody asked to
change. Follow the code around yours by hand instead. One complaint is known and not yours:
`icon_resource` in `crates/earrust-app/build.rs`.

`cargo fmt` does not find the language tables. Check those by their path, for example
`rustfmt --edition 2024 --check crates/earrust-app/src/strings/tr.rs`.

### Dependencies

`Cargo.lock` changes only when a dependency really changes. For a new one, say why the standard library
or a crate we already have is not enough, how much larger the release exe gets, and that its licence is
compatible with AGPL-3.0-or-later.

## Changes that people can see

- **Before and after pictures**, side by side, of the same state, in the light and in the dark theme.
  Add text scale 2 if texts or the layout change, and a short GIF or video if motion changes.
- **Take them in demo mode**, whose devices and apps are made up, and keep the rest of your desktop out
  of the picture. Attach them to the pull request instead of committing them.

  ```powershell
  cargo run -p earrust-app -- --demo --show --theme dark --text-scale 2 --lang de
  ```

  `--settings` opens the settings page, `--setup-page install:fresh` the setup on a pretended computer.
- **Texts exist in 14 languages**, one table each in `crates/earrust-app/src/strings`; a new or changed
  text goes into all of them. The tests notice a missing text, but not a wrong or a long one, so look
  at languages with long words at text scale 2 and say which. Turkish addresses the user formally
  ("siz"). Name the languages that a machine translated, so that a speaker can check them.
- **The look follows Windows**: light or dark, accent color, contrast themes and text size.
- **Animations are on by default**, and only EarRust's own setting *Animations* turns them off. The
  Windows setting *Animation effects* is ignored on purpose. If a change alters the default look or
  makes motion less smooth, say so; it must never happen silently.
- **New controls work with the keyboard** and have a name for screen readers, like the existing ones in
  `crates/earrust-app/src/components`.

## Changes that can cost performance

This means the flyout's frames, the level meters, the spectrum, the tray and the start. EarRust runs all
day, so measure release builds before and after, on the same computer, in `--demo`. Give

- processor time in percent of one core, over how many seconds and how many rounds,
- the processor, the refresh rate and how busy the computer was otherwise,
- the same with the flyout closed: in the tray EarRust has to stay at 0 %.

State a regression openly. It can be worth it, but the owner has to know.

## Documents

Documents change in the same pull request as what they describe. The readme exists in 14 languages:
`README.md` is Turkish, `readme/README.<tag>.md` are the others. Change those you can write. For the
rest, use a machine translation and name it in the pull request, or list them as open for the owner.

The feature pictures in the readme files are drawn from the app's texts and version. After changing
either, run `python docs/images/features/generate.py` instead of editing the pictures.

## AI-assisted work

Welcome, and held to the same bar as everything else. If an AI tool wrote, reviewed, translated, tested
or measured any part, say which tool, which exact model, at which reasoning effort or mode and in which
role; whether subagents or several models were used and how the work was split; what a human has read
and tried; and what the agent reported but nobody has verified. For example:

> | Tool and model | Effort or mode | Role |
> | --- | --- | --- |
> | Claude Code, Claude Opus 5.6 | high | Supervisor: planned, merged, ran the checks |
> | Subagent, Claude Opus 5.6 | medium | Wrote `flyout/scroll.rs` and its tests |
> | Subagent, Claude Opus 5.6 | high | Reviewed the diff, had written none of it |
>
> - Read by a human: all of `scroll.rs`, not the tests
> - Tried by a human: scrolling with wheel and keyboard in `--demo`, dark theme, 150 % scale
> - Reported by the agent, not verified by anybody: that nothing changes on a 60 Hz display

Whoever opens the pull request answers for all of it, whoever typed it. AI use that is not disclosed,
invented test results and claims that cannot be verified are reasons to close a pull request.

## Privacy, security and licence

- **No personal data** in commits, pictures, logs or pull requests: no real device names, user names
  (also in paths such as `C:\Users\<name>`), e-mail addresses or tokens. Requests that the program sends
  name only the generic client `earrust-update`, nothing about the user or the computer.
- **Do not describe a security problem in a public issue.** Use *Report a vulnerability* on the
  [Security page](https://github.com/JustGripex/EarRust/security) of the repository. If that button is
  not there, open an issue that only asks for a private channel, without any details.
- **Contributions are licensed under [AGPL-3.0-or-later](LICENSE)**, like the project. State the origin
  and licence of code from elsewhere, as [vendor/README.md](vendor/README.md) does.
- Please stay friendly and stick to the matter; that goes for everybody here.
