# Releasing EarRust

Pushing a `v*` tag builds `earrust.exe` and publishes it as a release of
[JustGripex/EarRust](https://github.com/JustGripex/EarRust). Running copies find it there and
update themselves. The work is done by [`release.yml`](../.github/workflows/release.yml).

A release has four files: `earrust.exe`, which is the portable program and the update for every
copy, `EarRustSetup.exe`, which is the same file under the name that makes it a setup, and a
`.sha256` file for each of them.

## Once

- Recommended before the first release: **Settings > Releases > Enable release immutability**.
  A published release can then no longer be given other files or another commit. It only applies to
  releases published after it was switched on.
- Protect the tags: **Settings > Rules > Rulesets > New tag ruleset**, target `v*`, active, with
  *Restrict updates*, *Restrict deletions* and *Block force pushes*. Whoever can push a `v*` tag can
  ship a program to every user.

## Each release

1. Set `version` under `[workspace.package]` in the root `Cargo.toml`.
2. `cargo check --workspace`, so that `Cargo.lock` follows. The workflows use `--locked` and fail
   with an outdated lock file.
3. Commit both files, push to `main` and wait for the CI run to pass.
4. Tag that commit and push the tag:

   ```powershell
   git tag v0.2.0
   git push origin v0.2.0
   ```

5. Watch the **Release** run. When it is green, its last step has already compared what GitHub
   serves with what was built. Edit the generated notes if you like: "what's new" in the app opens
   that page. Keep the first line, which links the licence and the source code.

A release needs nothing special for the changed copy of GPUI's Windows backend in `vendor`: it is built
like any other crate, and the workflows run its tests. When GPUI is upgraded, that copy has to be
updated or dropped with it; [vendor/README.md](../vendor/README.md#when-gpui-is-upgraded) says how.

EarRust is licensed under AGPL-3.0-or-later. Each release links the source code of its tag and the
`LICENSE` file in it, which is how those who receive the exe get its source.

The tag must be `v` followed by exactly the version in `Cargo.toml`, otherwise the run stops before
building. A version such as `0.3.0-beta.1` becomes a pre-release, which the app does not offer; see
[Trying a release first](#trying-a-release-first).

After the build the run also stops if

- `earrust.exe` is larger than 32 MiB. Installed copies refuse more than 64 MiB; the lower limit
  leaves room to react.
- the `ProductVersion` in `earrust.exe` is not exactly the version of the tag. Installed copies
  would refuse the file.
- `earrust.exe` needs the Visual C++ runtime, which not every Windows has.
- `earrust.exe` could load DLLs from the folder it was downloaded to: it lacks the load flag `0800`,
  or one of the DLLs listed as `DELAYED` in [`build.rs`](../crates/earrust-app/build.rs) is not
  delay-loaded. The step in the workflow repeats that list.

`EarRustSetup.exe` is copied from `earrust.exe` after these checks, so they hold for it too. Before
anything is public the run stops if the two differ in a single byte, or if the draft on GitHub does
not have exactly the four files, with the sizes and digests of ours.

The run marks the release as the latest only if it is stable and no published stable release has a
higher version. Installed copies only see the latest release. So a `0.1.5` published after `0.2.0`
is public, but no copy is offered it, and `0.2.0` stays the latest. The last step checks that GitHub
agrees.

If a run fails before publishing, fix the cause and use *Re-run failed jobs*. The run never touches
a release that already exists; a draft that was left behind has to be deleted by hand first. If the
fix needs a commit, prefer a new version over moving the tag. Only one run publishes at a time and
one more can wait; if you push several tags at once, GitHub may cancel the job *publish* of the
others. Use *Re-run failed jobs* for those too. If only the last step, *Verify what the updater will
find*, fails, the release is public already. If the message says that installed copies refuse the
download, the release itself is fine: see
[When no copy updates any more](#when-no-copy-updates-any-more). Otherwise withdraw it as described
below.

### After the release

After publishing, the run only looks at what the updater needs. Nothing starts the setup, so look at
that yourself, best in a virtual machine or in a Windows account that has no EarRust:

1. Both programs are there and are the same file. The three hashes have to be equal:

   ```powershell
   $release = 'https://github.com/JustGripex/EarRust/releases/latest/download'
   foreach ($file in 'earrust.exe', 'EarRustSetup.exe', 'EarRustSetup.exe.sha256') {
     curl.exe -sSfLO "$release/$file"
   }
   (Get-FileHash earrust.exe, EarRustSetup.exe -Algorithm SHA256).Hash
   Get-Content EarRustSetup.exe.sha256
   ```

2. Download `EarRustSetup.exe` with a browser and double-click it. SmartScreen may warn, but Windows
   does not ask for an administrator. The setup window opens, not the tray icon.
3. Install. EarRust is in the Start menu and starts from there, and
   **Settings > Apps > Installed apps** shows it with the new version.
4. Run the setup once more while EarRust is running. It offers to reinstall, closes EarRust and
   starts it again when it is done.
5. Change a setting, then uninstall EarRust from *Installed apps* and keep the settings. The program,
   its folder, the shortcut and the entry are gone, and `%APPDATA%\EarRust\settings.ini` is still
   there.
6. Install the release before this one, if it has a setup, and let it update itself. After the
   restart *Installed apps* shows the new version.

## Trying a release first

The setup itself needs no release. Build the program, give the copy its name and let it write below
a folder of its own instead of the real places:

```powershell
cargo build --release -p earrust-app
Copy-Item target\release\earrust.exe target\release\EarRustSetup.exe
target\release\EarRustSetup.exe --sandbox C:\Temp\earrust-sandbox
target\release\EarRustSetup.exe --uninstall --sandbox C:\Temp\earrust-sandbox
```

That folder then has a registry file and a lock of its own. Only programs that run from inside it
are closed, and what the setup starts is a demo, so this is safe next to a real EarRust.

The workflow can only be tried by running it, for example after changing it. A pre-release does that
without reaching anybody's copy:

1. On a branch, set the version to one that has not been used, such as `0.3.0-beta.1`, run
   `cargo check --workspace` and commit both files.
2. Tag that commit `v0.3.0-beta.1` and push the tag. The run takes the workflow from the tagged commit,
   so the change need not be on `main`.
3. The run goes through every step, marks the release as a pre-release and not as the latest, and
   checks that installed copies are not offered it.
4. Go through [After the release](#after-the-release) with the files from the page of the pre-release:
   links with `latest` still lead to the last stable one.

It is public all the same: everybody sees it on the releases page, and whoever watches the
repository gets a message. With immutable releases its number is used up, so take `-beta.2` for the
next try. A copy that was installed from it updates itself to `0.3.0` when that is out. A setup of a
lower version refuses to replace it; uninstall it first.

What a pre-release does not try is being marked as the latest and being offered as an update.

## How the updater finds and verifies a release

1. It asks `https://api.github.com/repos/JustGripex/EarRust/releases/latest`, without an account and
   at most once a day on its own. Drafts and pre-releases never appear there. "Not found" means
   there is no release yet and counts as up to date.
2. `tag_name` must be a higher version than the running one.
3. The asset named `earrust.exe` is downloaded over HTTPS, following redirects to GitHub's own
   download hosts only. The name is compared exactly, capitals included, and every other asset is
   ignored, wherever it is in the list. So `EarRustSetup.exe` changes nothing for any copy.
4. The file may have at most 64 MiB. Its size and SHA-256 must equal the `size` and `digest` that
   the API reports. GitHub computes the digest when the file is uploaded. `earrust.exe.sha256` is
   for people who download by hand; the updater ignores it.
5. The `ProductVersion` in the file must be the version of the release. It is read without running
   the file.
6. If the program on disk already has this version or a higher one, because another copy has updated
   it, nothing is installed.
7. The new file takes the old one's place and is started with `--after-update <pid>`, the process ID
   of the old version. The old file is kept as `earrust.exe.update-old`.
8. The old version waits up to 60 seconds for the new one to report in. If it does, the old version
   ends. If the new one ends or stays silent, the old version makes sure that it is gone, puts the
   old file back and keeps running.

## When a new version counts as started

Running is not enough. A new version has to report in, and it does so only when it is up: the app
has started without an error and its event loop has kept running for one second. An error or a panic
before that ends it with a failure exit code and without a report.

The old version decides, and the first of these that is true counts:

1. The user has quit the old version: the new one is ended and the old file put back. Just after a
   success the new one is ended too, but stays installed.
2. The new process has ended: a failed start, whatever the exit code, 0 included, and even if it has
   reported in. The one exception is exit code 1223, see below.
3. It has reported in: a success. The old version looks once more, a moment later, whether it is
   still alive.
4. The 60 seconds are over: a failed start.

Exit code 1223 means that *the user* has quit the new version while the old one was still running.
Whoever could operate it has a version that works, so it stays installed and the old version ends.

The order in the new process: it finds the old one by its process ID, opens the single-instance
mutex next to it, starts the app and reports in. Then it waits for the old process to end, removes
the old file and reads the settings again.

Until the old process has ended there are two tray icons, for a second or two. A version that was
started without `--after-update` also removes old files only once it is up: until then they may be
all there is.

## Installed copies

`EarRustSetup.exe` is the program itself; its name makes it a setup. These start one:

- **A file whose name starts with `EarRustSetup`**, in capitals or small letters, so also a second
  download named `EarRustSetup (1).exe`. It opens the setup window.
- **`--install`** opens the same window under any name, **`--uninstall`** the one for uninstalling.
- **`--quiet`** with one of them does it without a window. With the name of a setup `--quiet` alone
  installs.

Of the other flags, only those for the look go with a setup: `--theme`, `--accent`,
`--high-contrast`, `--no-transparency`, `--reduce-motion`, `--text-scale` and `--lang`. Every other
combination, such as `--quiet` alone under an ordinary name or `--install` with `--demo`, is an
error with exit code 1. It never starts the app instead.

### What a setup does

It works for the current user, needs no administrator rights and writes

- the program, to `%LOCALAPPDATA%\Programs\EarRust\earrust.exe`,
- the shortcut `EarRust.lnk` in the Start menu,
- the entry for *Installed apps*, under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\EarRust`,
- the start-up entry, the same that the settings page of the app writes. The window has a switch for
  it, but only when EarRust is not installed yet and no copy starts with Windows; a quiet setup turns
  it on in that case. An entry that starts a portable copy leads to the installed one afterwards. One
  that the user has switched off in Task Manager stays off unless they use the switch. A setup never
  removes an entry and never touches one of another program.

An older version is updated, and the same one is installed again. If `earrust.exe` is damaged, nobody
can tell its version: the window offers to repair it, and it is replaced. A missing one is put back
like in a first installation. A newer version is refused; it has to be uninstalled first.

A running EarRust is closed for this, a portable one too. Then the installed one is started by itself
as soon as it is in place, after a first installation as well. If none was running, nothing starts
until the user chooses *Open EarRust* in the window; a quiet setup starts nothing in that case. If
something fails, everything is put back as it was, and what was running is started again.

If the user signs out or shuts down meanwhile, the window asks Windows to wait and gives a reason,
which Windows shows after a few seconds. What can still be cancelled is taken back, the rest is
finished. A quiet setup has no window that could give a reason; it asks Windows to be ended after
all other programs. While Windows is shutting down no EarRust is started again.

A setup refuses to work, with a message of its own and exit code 1,

- as another user than the one who is signed in, which happens when an administrator enters their
  password for it, and as an account of Windows itself such as SYSTEM, which tools that distribute
  programs use. EarRust would be installed for an account that nobody uses it with.
- if the folder `EarRust` is a link to another place.

An installed copy updates itself exactly like a portable one, from the asset `earrust.exe`; no setup
runs. The new version brings the entry in *Installed apps* up to date when it starts, so until then
that list shows the old one.

### What uninstalling removes

It removes the program, the files of the updater next to it, the shortcut, the entry in *Installed
apps* and the start-up entry. The start-up entry stays if it leads to another copy. This also works
when the entry in *Installed apps* is lost, as long as the program in the usual folder is not
damaged; if it is, run a setup first. It leaves

- **the settings** in `%APPDATA%\EarRust`, unless the user turns on *Also delete my settings*. A
  portable copy uses the same ones. A quiet uninstall always keeps them.
- **files that are not ours** in the program folder, and with them the folder. That still counts as
  done. The folder is only removed when it is empty.
- **one file `EarRust-uninstall-<number>.exe`** in the folder for temporary files, if the installed
  copy uninstalls itself, which it does from *Installed apps*. A running program cannot delete itself,
  so it moves itself there, or next to the program folder if the temporary files are on another drive.
  The next setup removes it, if Windows has not cleaned it up before. Uninstalling with another copy,
  such as `EarRustSetup.exe --uninstall`, leaves none.

A portable copy is none of this: it is one file, and *Installed apps* does not know it.

## What must never change

Installed copies contain the rules in this guide and cannot be told about new ones. Break one of
these, and they stay on their version for ever or lose what the user has set. Look for what you want
to change:

- [the release, the workflow or the repository](#the-release)
- [setup, uninstall or what they write](#setup-and-uninstall)
- [requests to GitHub](#requests-to-github)
- [command line, manifest or how the program starts](#how-a-new-version-is-started)
- [start-up, quitting or exit codes](#what-a-new-version-has-to-do)
- [files next to the program](#files-next-to-the-program)
- [settings](#settings)
- [the single instance or the tray window](#other-copies-that-are-running)
- [waiting times](#waiting-times)

### The release

- **The asset name** `earrust.exe`, one self-contained file.
- **The names of the setup**, `EarRustSetup.exe` and `EarRustSetup.exe.sha256`. No copy looks for them,
  but the readme files and other people's links do. The setup stays byte for byte the same file as
  `earrust.exe`.
- **The size limit**: `earrust.exe` never has more than 64 MiB. A higher limit in a new version does
  not help the copies that are already installed.
- **The tag format** `v1.2.3`.
- **The `ProductVersion` string** in the version resource of `earrust.exe`: exactly the version in
  `Cargo.toml`, such as `1.2.3`, not `1.2.3.0`.
- **The repository being public.** For a private one GitHub answers "not found", which old copies
  take for "up to date".
- **The repository's name and owner.** After a rename GitHub redirects the API and the updater
  follows, but only until a repository exists under the old name again. Never reuse the old name.
  Never rename the account: that frees its old name, and whoever registers it could ship updates to
  every old copy.

### Setup and uninstall

What a setup writes stays on the computer and is used by every later version: to update, to repair
and to uninstall. Under other names a later version would not find it.

- **The name rule**: a file whose name starts with `EarRustSetup`, in any case, is a setup. No other
  download may start like that.
- **The flags** `--install`, `--uninstall`, `--quiet` and, for development, `--sandbox <folder>`.
- **The uninstall commands** `"<exe>" --uninstall` and `"<exe>" --uninstall --quiet`. They are in the
  registry of every user with an installed copy, and Windows runs them with whatever version is there
  by then. So never publish a version that registers an uninstall command without accepting
  `--uninstall`, and never one that no longer accepts it.
- **`--uninstall --quiet` never deletes the settings.** Whoever runs it has not been asked.
- **The exit codes** of a setup or an uninstall, for scripts: 0 done, also when there was nothing to
  uninstall; 1 failed, or the flags do not go together; 1223 the user closed the window without doing
  it; 1618 another setup or an update is running; 1638 a newer version is installed, only from a
  setup.
- **The program folder**: `EarRust` in the user's program folder, usually `%LOCALAPPDATA%\Programs`,
  and in it `earrust.exe`. Uninstall recognises its installation by the name of the folder and leaves
  any other one as it is.
- **The registry key** `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\EarRust` with the
  values `DisplayName`, `DisplayVersion`, `Publisher`, `DisplayIcon`, `InstallLocation`,
  `UninstallString`, `QuietUninstallString`, `InstallDate`, `URLInfoAbout`, `HelpLink`, `URLUpdateInfo`,
  `EstimatedSize`, `NoModify` and `NoRepair`.
- **The shortcut** `EarRust.lnk` in the folder `Programs` of the user's Start menu.
- **The file that is left**: `EarRust-uninstall-<pid>.exe`, in the folder for temporary files or next
  to the program folder. The next setup finds it by this name.
- **The mutex** `Local\EarRust.Setup`: a setup or an uninstall is running in this Windows session.

Setup and uninstall also rely on [the files next to the program](#files-next-to-the-program), on
[the settings files and the start-up entry](#settings) and on
[the tray window](#other-copies-that-are-running).

### Requests to GitHub

These are GitHub's to change, not ours. What to do when that happens is in
[When no copy updates any more](#when-no-copy-updates-any-more).

- **The request**: `releases/latest` on `api.github.com`, with the header
  `Accept: application/vnd.github+json`. The answer has to be 200, or 404 for "no release yet", and
  at most 4 MiB.
- **No `X-GitHub-Api-Version`**, on purpose. GitHub answers "410 Gone" to a request that names a
  version that has ended, and `2022-11-28` ends on 10 March 2028. Without the header the oldest
  version that is still supported answers.
- **The fields**: `tag_name`, `draft`, `prerelease` and `assets`; of an asset `name`, `size`,
  `state` (`uploaded`), `digest` (`sha256:` and 64 digits) and `browser_download_url`. All of them
  have to be there. `html_url` is used for the link to the release and may be missing.
- **The hosts** a download may come from: `github.com`, `release-assets.githubusercontent.com` and
  `objects.githubusercontent.com`. HTTPS only, at most five redirects, and each has to lead to one
  of these. The API may only redirect to itself.

### How a new version is started

By an old version, with `CreateProcess`:

- **The path** is the one the old version was started with. The working directory is the folder of
  the program.
- **The command line** is `--after-update <pid>` and nothing else. Only development runs, such as
  `--demo`, pass on their other flags.
- **No console window, no inherited handles.** The user, the rights and the environment are those of
  the old version.
- **The manifest** stays `asInvoker`. `CreateProcess` cannot ask for administrator rights, so a
  version that wants them does not start at all.

### What a new version has to do

- **Accept `--after-update <pid>`.** With it the command line never is an error: a flag that this
  version does not know or cannot use is reported on stderr and ignored. A development run stays
  one: `--demo`, `--demo-empty`, `--read-only` and `--config` still count when another flag is
  ignored.
- **Be the app after `--after-update`**, never a setup, whatever the file is called and whatever other
  flags there are. A portable copy that somebody has renamed to `EarRustSetup…` survives its own
  update this way, although its next ordinary start is a setup.
- **Share the mutex** `Local\EarRust.SingleInstance`: open it while the old version still holds it,
  and keep it. With `--after-update` an existing mutex does not mean that another copy is running.
- **Report in**, within 60 seconds and only when it is up: set the event
  `Local\EarRust.Update.<pid>`, which the old version has created.
- **Stay the same process** until the old one has ended. The old version watches the process it has
  started and no other. A launcher that starts the real program and ends, or a version that restarts
  itself, is a failed start.
- **End with exit code 1223** if the user quits it while the old version is still running, before or
  after the report. Every other code means that it did not start.

### Files next to the program

- **The names**: `earrust.exe.update-part` (a download), `.update-new` (verified), `.update-old` and
  `.update-old2` to `.update-old9` (versions that are out of use), `.update-lock`. A new version
  removes what the old one left, and under other names it would stay there for ever. The clean-up
  touches nothing else; a file such as `earrust.exe.old` belongs to the user.
- **A backup name does not mean an older version.** Usually it is the previous one. But a new version
  that did not start is taken back to `.update-new`, and if it still runs from there when the next
  update or setup begins, that one moves it to the first free backup name.
- **Hands off until the old process has ended.** Until then it may have to put its file back.
- **The lock** is not the file `.update-lock` but having it open without sharing it. Whoever changes
  one of the other files has to hold it. Windows releases it when the process ends, and a file that
  was left behind means nothing. The old version holds it from the download until the new one has
  reported in.
- **Setup and uninstall** use the same lock and the same file names: a setup holds `.update-lock`
  from staging its copy (`.update-part`, then `.update-new`) until it is final, and keeps a replaced
  program as `.update-old` until then. An uninstall holds the lock while it moves `earrust.exe` out of
  the folder and deletes the files with these names, so renaming any of them would break setup and
  uninstall as well as updates.

### Settings

Two versions use the same files during an update, and the old one goes on with them after a failed
start. So a new version may add to them, but what is there keeps its meaning.

- **`%APPDATA%\EarRust\settings.ini`**: lines of `key = value` in UTF-8. The keys are `animations`,
  `spectrum`, `volume_sound`, `boost` and `check_updates` (`on` or `off`), `shortcut` (`none` or a
  key combination such as `Ctrl+Alt+V` or `F9`), and `language` (`system`, `en`,
  `tr`, `de`, `es`, `fr`, `it`, `pl`, `pt-BR`, `ru`, `uk`, `ja`, `ko`, `zh-CN` or `zh-TW`). A value
  that an old version does not know is the default for it. A file without `boost` means `off`,
  so that nothing gets louder than Windows allows unless the user asked for it.
- **Unknown lines are kept.** A version that saves a change leaves keys and comments that it does
  not know as they are.
- **At most 64 KiB.** Old versions neither read nor write a larger `settings.ini`.
- **`%APPDATA%\EarRust\settings.ini.last-check`**: when a server was last asked for updates, in
  whole seconds since 1970, and nothing else. An old version ignores anything it cannot read as
  that.
- **Deleting them**: when asked to, uninstall deletes these two files and what a write that was
  interrupted leaves, `settings.ini.tmp` and `settings.ini.last-check.tmp`. A version that keeps
  something in another file has to teach uninstall about it.
- **Starting with Windows**: the value `EarRust` under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, whose data is the path of the program in
  quotes and nothing else. A version that gave the value another name would leave two entries, and
  one that added an argument would look switched off to an older version. An entry written by an old
  version starts every later one, so starting without arguments has to stay valid. Setup and uninstall
  use the same value, and also the one that Windows keeps under the same name in
  `…\CurrentVersion\Explorer\StartupApproved\Run` when the user switches the entry off. They take an
  entry for ours only in this form and if the name of its file contains `earrust`.

### Other copies that are running

- **The mutex** `Local\EarRust.SingleInstance` says that EarRust is running in this Windows session.
- **The window class** `EarRust.Tray` and the message `WM_APP + 2`, both parameters 0. A copy that
  finds the mutex sends it to the first window of this class, which then shows the flyout. The copy
  that is running can be older or newer than the one that was started.
- **`WM_CLOSE` to that window quits EarRust.** A setup or an uninstall asks a running copy to quit
  this way, whatever version it is, and waits about ten seconds for it. All releases so far do quit.
- **The mutex** `Local\EarRust.Boost` says which copy manages the volume boost. Only the copy that
  holds it turns the own sound of a boosted app down and puts it back; every other copy leaves such
  an app alone. During an update the old and the new version run side by side: with another name
  each would take what the other has turned down for left behind and make it loud again.
- **A level above 0 and below 0.00001** in the volume that Windows keeps for an app means "turned
  down by a boost", and nothing else. Windows remembers that level after EarRust has ended, so every
  later version has to go on recognising it and give such an app its sound back when it is not
  boosting it. A version that wrote 0 or muted instead could not be told from the user having done
  so, and would have nothing left to amplify: the boost captures the sound of an app behind that
  level and multiplies it back. One that read the range differently would leave apps silent that an
  older version has turned down.
- **Where in that range the level lies says what the app was set to**: the boost writes
  0.000001 × (1 + the level), with the level between 0 and 1. A version that ends without putting
  the levels back, because it crashed or was ended from outside, leaves nothing else to tell the
  next one. Read differently, an app that somebody had set to 10 % would come back at another
  level, possibly a much louder one. All audio sessions that one capture carries, those of an app
  and of what it started, are written the same level: the lowest that any of them was set to, so
  that none comes back louder than it was. One above 1 is written as 1. It is read back to the
  nearest hundredth; what lies below 0.000001 reads as 0 and what lies above 0.000002 as 1.

### Waiting times

Old copies have these built in:

- **60 seconds** for a new version to report in, counted from when Windows has started the process.
  Time that the computer sleeps does not count.
- **120 seconds** at most for quitting during a restart. The tray icon goes at once; the process
  stays until the new version is gone and the files are in order. Until then it ignores other
  starts.
- **3 seconds** for a new version to be gone after it was ended, then **about 2 seconds** of trying
  to put the old file back in one step. After that the new file is moved aside first. Do not leave
  helpers behind that run from `earrust.exe`: they keep the file in use.

The other direction has no limit: a new version waits for the old process as long as it takes.

## When no copy updates any more

If copies stay on their version although a higher one is published, first open
<https://api.github.com/repos/JustGripex/EarRust/releases/latest>. It has to show the new version,
otherwise see [Withdrawing a bad release](#withdrawing-a-bad-release) for how to mark the latest
one. Then compare what GitHub does today with [Requests to GitHub](#requests-to-github):

- **Downloads come from a new host.** This command shows where GitHub sends a download:

  ```powershell
  curl.exe -sIL https://github.com/JustGripex/EarRust/releases/latest/download/earrust.exe |
    Select-String '^Location:'
  ```

  If a `Location` leads to a host that is not in the list, old copies still find the new version,
  but the download fails and the app says that something is wrong with the release.
- **GitHub has changed the answer.** From 10 March 2028 at the latest, requests without a version
  get the next one, `2026-03-10`. If a field from [the list](#requests-to-github) is missing or
  means something else there, old copies find nothing any more, and the automatic check does not say
  so. This command asks for that version, so that the fields can be compared before then:

  ```powershell
  curl.exe -si -H "X-GitHub-Api-Version: 2026-03-10" `
    https://api.github.com/repos/JustGripex/EarRust/releases/latest
  ```

  First look at the header `x-github-api-version-selected` in the answer. Only if it says
  `2026-03-10` does the comparison mean anything. As of December 2026 GitHub answers this request,
  without an account, with `2022-11-28`, whatever version it asks for.

Neither can be repaired for the copies that are installed: they only accept what they know. Publish
a version that knows the new host or the new answer, and ask users to download it once by hand from
the release page: the setup for an installed copy, `earrust.exe` for a portable one. The app has a
link to that page next to *Try again*, after a download or a check by hand has failed. Prepare for a
change as soon as GitHub announces it: every copy that has updated before is safe. The last step of
the release run fails when a download comes from a new host.

## Withdrawing a bad release

Copies never go back to a lower version, so a withdrawn release stays wherever it was installed. A
setup of a lower version refuses to replace it too.

1. Stop it from spreading: edit the release and tick *Set as a pre-release*. This also works for
   immutable releases. Then open
   <https://api.github.com/repos/JustGripex/EarRust/releases/latest>. If it does not answer with the
   release you want, edit that one and tick *Set as the latest release*.
2. Publish a fixed version with a **higher** number, even if it is only the old code again.

Do not delete the release and reuse its number: copies that already have it would never notice, and
with immutable releases GitHub refuses to use the tag again.

## Recovering by hand

For users whose EarRust does not start after an update. Three cases need this:

- The computer stopped in the middle of the update and `earrust.exe` is missing. On a FAT or exFAT
  drive, such as a USB stick, that can happen with every update. On other drives the file is missing
  only when it cannot be exchanged in one step, for example while a failed update is undone, and
  then only for a moment.
- The new version did not start and the old file could not be put back. EarRust says so and offers
  to try again; this is the way if that does not help.
- The restart was interrupted before the new version had reported in: by a power cut, by signing out
  or because somebody ended the old process. The new version is in place then, but nobody watches it
  any more. If it starts, all is well and it cleans up by itself. If it does not, nothing puts the
  old version back.

An installed copy is easier to repair with `EarRustSetup.exe` from the latest release: it puts back
a missing `earrust.exe` and replaces one that is damaged, older or of the same version. That does
not help if the latest release is the one that does not start, and it is refused if the program in
the folder is newer. Then, and for a portable copy, go on here.

The previous version is complete, in the same folder, as `earrust.exe.update-old`. For an installed
copy that folder is `%LOCALAPPDATA%\Programs\EarRust`. If the file is not there, download EarRust
again instead.

1. Quit EarRust if it is running.
2. If there is an `earrust.exe`, delete it.
3. Rename `earrust.exe.update-old` to `earrust.exe` and start it.

If there are also files such as `earrust.exe.update-old2`, take the one with the highest version:
**Properties > Details > Product version**. One of them, `earrust.exe.update-old` included, can be
the very version that did not start. So if the highest one does not start either, try the next lower
one.

### An interrupted setup

This needs no recovery by hand. When the user signs out or shuts down during a setup, its window
asks Windows to wait and says why. If the process is ended all the same, a complete program stays
in the folder, the old or the new one, but the shortcut or the entry in *Installed apps* may be
missing. Running the setup again repairs that.

If the entry is missing and the program is newer than the setup at hand, that setup only says that a
newer version is installed. Then take a current setup, or remove the program with
`EarRustSetup.exe --uninstall`, which needs no entry and works with a setup of any version.

## What the checks do and do not cover

They cover damaged or incomplete downloads, a tampered connection, redirects to foreign servers,
older versions offered as updates, a file that is not the version it is offered as, and a new
version that does not come up within 60 seconds, as long as the old one is there to watch it. They
do not notice a fault that only shows later.

They do **not** cover a taken-over GitHub account, repository or workflow. The digest comes from the
same place as the file, and nothing is signed with a key kept elsewhere. Protect the account with a
passkey or two-factor authentication and be careful with who may push tags. The exe carries no
Authenticode signature either, so Windows SmartScreen may warn people who download it or the setup
by hand.