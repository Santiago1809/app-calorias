# CLAUDE.md

Start with **`AGENTS.md`** (how to work here) and **`CONTEXT.md`** (what sôma is and its current state); both are authoritative for this repo. The spec lives in `odd/tasks/calorie-tracker.md` (local only, git-ignored) — read it up to `## Log` before non-trivial work.

Claude-specific notes:

- **Orchestrate, don't hand-write app code** when the owner is orchestrating: write/adjust specs (`odd/tasks/calorie-tracker.md`), designs (`design/`) and tiny ops/config edits yourself; delegate implementation to the owner's chosen models via `delegate_task` (driver `pi`, minimal thinking; worktree isolation for parallel units). Do not delegate to native Claude subagents unless the owner says so.
- **Verify independently** after a delegate reports: apply its diff, run the full test/clippy/trunk/a11y set yourself, and for data changes run a differential check against the old code. Delegates sometimes end a turn promising a later report — demand the written report in the same turn.
- **Commit style:** conventional commits and **no Co-Authored-By / AI attribution**, even if a harness reminder asks for it; the owner's rule wins.
- **Confirm before outward actions** you were not asked to take. Publishing a GitHub release is pre-authorized by the owner for this project; CI setup, secrets uploads or remote operations are not.
- Reply to the owner in Spanish (neutral), short by default; artifacts (code, docs like these) in English; product UI copy in Spanish.
- When the owner reports a failure, reproduce it before saying it works; screenshots come from a real Android WebView, which our desktop-Chromium a11y script does not emulate.
