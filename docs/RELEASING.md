# Releasing EarRust

Pushing a `v*` tag builds `earrust.exe` and publishes it as a release of
[JustGripex/EarRust](https://github.com/JustGripex/EarRust). Running copies find it there and
update themselves. The work is done by [`release.yml`](../.github/workflows/release.yml).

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

EarRust is licensed under AGPL-3.0-or-later. Each release links the source code of its tag and the
`LICENSE` file in it, which is how those who receive the exe get its source.

The tag must be `v` followed by exactly the version in `Cargo.toml`, otherwise the run stops before
building. A version such as `0.3.0-beta.1` becomes a pre-release, which the app does not offer.

If a run fails before publishing, fix the cause and use *Re-run failed jobs*. The run never touches a
release that already exists; a draft that was left behind has to be deleted by hand first. If the
fix needs a commit, prefer a new version over moving the tag. If only the last step, *Verify what the
updater will find*, fails, the release is public already: withdraw it as described below.

## How the updater finds and verifies a release

1. It asks `https://api.github.com/repos/JustGripex/EarRust/releases/latest`, without an account and
   at most once a day on its own. Drafts and pre-releases never appear there. "Not found" means
   there is no release yet and counts as up to date.
2. `tag_name` must be a higher version than the running one.
3. The asset named `earrust.exe` is downloaded over HTTPS, following redirects to GitHub's own
   download hosts only.
4. Its size and SHA-256 must equal the `size` and `digest` that the API reports. GitHub computes the
   digest when the file is uploaded. `earrust.exe.sha256` is for people who download by hand; the
   updater ignores it.
5. The new file takes the old one's place and is started with `--after-update <pid>`. If it does not
   start, the old version is put back.

## What must never change

Installed copies contain the rules above and cannot be told about new ones. Breaking any of these
leaves them on their version for ever:

- **The asset name** `earrust.exe`, one self-contained file.
- **The tag format** `v1.2.3`.
- **`--after-update <pid>`**: every future version has to accept it and call `await_predecessor`
  early. An old version is what starts the new one, and it rolls back a program that exits at once.
- **The repository being public.** For a private one GitHub answers "not found", which old copies
  take for "up to date".
- **The repository's name and owner.** After a rename GitHub redirects the API and the updater
  follows, but only until a repository exists under the old name again. Never reuse the old name.
  Never rename the account: that frees its old name, and whoever registers it could ship updates to
  every old copy.

## Withdrawing a bad release

Copies never go back to a lower version, so a withdrawn release stays wherever it was installed.

1. Stop it from spreading: edit the release and tick *Set as a pre-release*. `releases/latest` then
   answers with the one before. This also works for immutable releases.
2. Publish a fixed version with a **higher** number, even if it is only the old code again.

Do not delete the release and reuse its number: copies that already have it would never notice, and
with immutable releases GitHub refuses to use the tag again.

## What the checks do and do not cover

They cover damaged or incomplete downloads, a tampered connection, redirects to foreign servers,
older versions offered as updates, and a new version that does not start.

They do **not** cover a taken-over GitHub account, repository or workflow. The digest comes from the
same place as the file, and nothing is signed with a key kept elsewhere. Protect the account with a
passkey or two-factor authentication and be careful with who may push tags. The exe carries no
Authenticode signature either, so Windows SmartScreen may warn people who download it by hand.
