# Working on SongLight

- One version a day. Record every change people would notice with `cargo run -p release -- add <Added|Changed|Fixed|Removed|Security> "..."`. Never write a second version for the same date: once today's is released, the tool starts tomorrow's.
- **Every feature has an automatic check.** A new one ships with a test that uses it the way a person does, in the same commit, and the test's name says what works when it passes. Anything in the window goes in `src/ui/checks.rs`, which reads the window, presses its buttons and looks at what changed; the Android app in `android/emulator-test.sh`; SongLight Box in `src/host/web.rs`. They all run before every release, and a failure stops it. Never delete or loosen one to get green.
- Nobody ticks anything off, so don't write "### Try it" lists. Older ones stay as they are.
- This repository is public. Never commit keys, tokens, certificates, internal addresses or people's details.
- Never add a workflow that runs on `pull_request`, `pull_request_target` or `issue_comment`: the runner is the owner's own PC.
- Tick finished ideas off ROADMAP.md by removing them.
- Run `cargo test --workspace` before committing. UK English.
