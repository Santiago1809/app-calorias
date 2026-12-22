# AGENTS.md — how to work in this repo

Audience: any coding agent (or human) touching **sôma**, a personal, free calorie-tracker Android app written in Rust. Read `CONTEXT.md` for what the product is and where it stands; this file is about *how to work*.

The repo and the published APKs are **public**. Never commit secrets, keys, tokens, personal data or real meal/weight data.

## Stack and layout

- `crates/calorias-core` — pure domain + adapters (Gemini, Open Food Facts, SQLite). All business rules live here and are unit-tested: `plan.rs`, `history.rs`, `routine.rs`, `domain.rs`, `exercise_*.rs`, `adapters/`.
- `crates/soma-stt` — dictation post-processing only (no model code).
- `landing/` — public site (Astro + GSAP, for Vercel). `pnpm dev`, `pnpm build`, `pnpm test` inside it. Links to `/descargar` need `data-astro-reload`, or the client router downloads the APK. Live at https://aioniq-soma.vercel.app (Vercel project `soma`, manual deploys from `landing/`); redeploy only with the owner's authorization.
- `src-tauri` — Tauri 2 Android shell: commands (`lib.rs`, `backend.rs`), updater, models, widget, photo, Kotlin plugins under `src-tauri/gen/android/app/src/main/java/com/soma/calorias/`.
- `ui` — Leptos CSR/WASM front end built with `trunk` (`main.rs` screens, `logic.rs` pure UI logic, `bridge.rs` command wrappers, `soma.css`).
- `design/` — static HTML/CSS mockups (source of truth for visuals), `DESIGN.md`, `PRODUCT.md`.
- `odd/tasks/calorie-tracker.md` — **the living spec, local only** (git-ignored: never commit it, and it is missing from fresh clones and worktrees, so pass its absolute path or the relevant `S#` text to delegates): numbered specs `S#` (quote the user verbatim), task table `T#`, and a `## Log` of user requests/corrections. Read it up to `## Log` before any non-trivial task; append to it when requirements change.
- `scripts/` — `a11y-check.mjs`, `publish-release.sh`, `fetch-sherpa-libs.sh`. `docs/` — feature notes (dictation, exercise images, cloud crypto).

Package id: `com.soma.calorias.debug` (debug builds are what we publish).

## Build, test, verify

Run from the repo root. If several agents work at once, **serialize builds** with `flock /tmp/soma-build.lock <command>`; run everything in the foreground.

```
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
(cd ui && trunk build --release)
node scripts/a11y-check.mjs            # needs ui/dist; also: A11Y_ROOT_FONT=200% node scripts/a11y-check.mjs
```

Android compile check: set `ANDROID_HOME=~/Android/Sdk`, `NDK_HOME=ANDROID_NDK_HOME=~/Android/Sdk/ndk/30.0.16248370`, `JAVA_HOME=/usr/lib/jvm/default`, add `$NDK/toolchains/llvm/prebuilt/linux-x86_64/bin` to `PATH`, then `cargo check -p soma --target aarch64-linux-android`. Kotlin is not compiled by the workspace tests; say so in your report when you change it.

`a11y-check.mjs` runs the built UI in headless desktop Chromium with a mocked backend. It does **not** reproduce the Android WebView (zoom-out on horizontal overflow, real images, real fonts). For layout work also test mobile emulation (411 px) with large images.

## Conventions that bite (learned the hard way)

- **Tauri commands take one `payload: XPayload` argument.** `ui/src/bridge.rs::invoke()` wraps every argument object as `{payload: …}`. A bare argument fails at runtime with "missing required key". `src-tauri/src/command_contract.rs` scans the source and enforces this; keep it green.
- **App data dir on Android is `activity.dataDir`** (`/data/user/0/<pkg>`), not `filesDir`. Kotlin code reading Rust-written files must use `applicationInfo.dataDir`.
- **Migrations are additive only** (new nullable/defaulted columns or tables, `serde(default)` on new fields). Never rewrite or drop user data. Prove it: create a DB with the old code, open it with the new code, compare raw rows (a scratch cargo project with a path dependency works).
- **XML comments cannot contain `--`** (it broke the manifest build once).
- **Units:** `FoodItem.grams` means "amount in the item's unit" (`g` or `ml`); macro "G" (fat) stays grams.
- **Exercise kinds:** `strength | cardio | mobility | bodyweight`; only strength shows the kg field. Inference is a pure, tested function in `routine.rs`.
- **Gemini:** never combine `google_search` grounding with a response schema in one call (truncated JSON / empty metadata). Research uses grounded text first, then a no-tools schema call. Errors: 429/5xx = "saturado", only 400/401/403 mention the key. The user's API key is entered in the app and stored on-device only; never log or commit it.
- **S17 rule:** any cancel/discard/delete first shows a confirmation dialog — safe option first, primary and autofocused; destructive option second with a red outline; Back/Escape = the safe option.
- **Navigation:** screens use `NavStack`/`nav()` (history API). A new screen needs `from_nav_name`, `nav_name` and `title` entries. Back goes through `perform_back`/`request_back`.
- **Flaky test:** `models::tests::delete_selected_clears_selection_and_select_requires_installed` failed twice under heavy parallel load and passes in isolation; rerun before assuming you broke it.

## UI and design

Aioniq dark system: `--ground #0D0D0D`, `--surface #1A1A1A`, `--seam #2E2E2E`, `--danger #FF6B5E`, orange `#FF5C00` only for capture, debits and unsaved changes (there is no `--bg`). Fonts Syne (display) / DM Sans. Touch targets ≥ 44–48 px, respect `prefers-reduced-motion`, everything reachable without gestures. Prototype in `design/index.html` + `design/soma.css` first, then port. The design hook's `monotonous-spacing` / `icon-tile-stack` warnings on back-button + title rows have been reviewed repeatedly as false positives.

**Language:** user-facing copy and the spec doc are **Spanish** (neutral register). Code, identifiers, comments, tests and commit messages are English.

## Testing discipline

Implement directly, then write **adversarial** tests (hostile inputs, boundaries, old-data compatibility, failure paths, injection attempts) — not TDD. Every observable effect of a rule gets asserted. Tests must not touch the network (mock HTTP) or the user's data. Never save anything into a real meal database during tests.

## Git and releases

- Conventional commits (`feat:`, `fix:`, `docs:`, `chore:`…). **No `Co-Authored-By` or other AI attribution lines.**
- Do not commit unless asked; work-unit commits are fine on the feature flow the owner approved. Never force-push.
- Release flow (owner-authorized, run only when actually releasing): bump `version` in `src-tauri/tauri.conf.json`, commit and push, then `scripts/publish-release.sh <version> "<notes>"` (builds the debug APK for aarch64, uploads `soma-<version>.apk` + `latest.json` to GitHub release `v<version>`). Check the log's `exit=` line, `gh release view v<ver> --json assets`, `latest.json` version, and that `HEAD == origin/main`. `SOMA_RELEASE_DRY_RUN=1` is the dry run; never run the script without it unless you are releasing. The APK must keep being signed with the same debug keystore or installed phones cannot update.

## Working with parallel agents

- Use `git worktree`/isolated checkouts for independent tasks; give each an explicit edit surface. Worktrees start from the committed HEAD, so commit specs/designs first.
- Merge by exporting the worktree diff (`git add -N . && git diff > x.patch`) and `git apply --3way x.patch` on main; conflicts in appended CSS/test modules are usually "keep both" — recompile afterwards because textual merges can interleave test modules.
- Subagents do not delete scratch directories and do not run `rm -rf`; report the path and let the orchestrator clean up. Finish in the same turn with a written report (files, test counts, results) — do not promise a later report.

## Privacy and safety

No secrets in the repo, APK or logs. Image and model downloads are allow-listed by host, size-capped and content-verified. Photo save/share accepts only a meal id, never a path.
