# AGENTS.md — RustOut

RustOut is a public Rust/GTK desktop app for Debian, Ubuntu and their derivatives. It helps people find and remove applications that their software center misses. Prefer the smallest correct, testable change.

## Language and structure

- Use English for identifiers, comments, test names, commit subjects, branch names and the reference README. The interface and READMEs support French and English. Keep both versions of user-visible strings in sync; use the language helpers in `src/i18n.rs`.
- `src/backend.rs` detects packages, validates identifiers, simulates APT removals and constructs package-manager commands. `src/main.rs` owns the GTK UI, user confirmation and read-only CLI. `src/local_apps.rs` limits manual removal to owned local binaries, validated shortcuts, and allowlisted data moved to the trash.
- Do not give parsing code access to the removal path. Keep command construction separate from UI rendering, and keep the app itself unprivileged.

## Safety and privacy

- Never remove anything while listing, searching, previewing, starting the app or running tests. Never test a real removal on the user's system; use fixtures or an isolated disposable environment.
- No silent or bulk removal, automatic dependency removal, or shell-built command strings. APT purge, Flatpak data deletion and moving allowlisted local data to the trash require an unchecked-by-default option, clear scope and explicit separate confirmation. Never infer personal folders from an application name, and prevent Flatpak data deletion if another installed ref shares that data. Do not remove essential or protected APT packages.
- Take targets only from installed entries, validate package names and exact Flatpak refs, and preserve the installation scope. Before removal, show the target and let the user cancel. APT must show a supported plan that removes only the target. Keep the final native confirmation; never bypass it or reuse authorization for another action.
- Report failure or unavailable backends clearly. Do not present an advisory APT simulation as a locked transaction, or Flatpak target verification as a full simulation.
- Do not execute desktop entries during listing or removal, or treat their contents as markup. The explicit Open action may launch a verified packaged desktop shortcut through GIO; local applications launch only their validated executable. Do not add telemetry. Never commit actual package inventories, private paths, credentials, material from another project, or build outputs.
- Manage dependencies through Cargo and commit `Cargo.lock`. Do not choose or change a project license, publish a release or install software without user authorization.

## Testing

Run `cargo fmt --check` when rustfmt is available, `cargo test --locked`, `cargo check --locked`, and `git diff --check`. For UI changes validate the real application entry point in a disposable display session. For backend changes add regression tests for malformed identifiers, package/scope mismatches, multi-package APT plans or cancellation as appropriate. Use synthetic fixtures; CI must not remove packages from the test host. Report what did not run and distinguish preview tests from actual removal tests.

## Git and documentation

- Use focused Conventional Commits in English (e.g. `fix(flatpak): preserve the installation scope`). Commit, push, merge and release only within the user's authorization. Never force-push or rewrite public history.
- Keep the README accurate when changing the supported sources, safeguards, build procedure or actual UI. Say which distribution versions have actually been tested. Do not imply support for AppImage, Snap or other distro package managers until verified.
