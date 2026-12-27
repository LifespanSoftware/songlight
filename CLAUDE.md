# Working on SongLight

- One version a day. Record every change people would notice with `cargo run -p release -- add <Added|Changed|Fixed|Removed|Security> "..."`. Never write a second version for the same date: once today's is released, the tool starts tomorrow's.
- Give each version a "### Try it" list, last in its section: steps a person can check by hand.
- This repository is public. Never commit keys, tokens, certificates, internal addresses or people's details.
- Never add a workflow that runs on `pull_request`, `pull_request_target` or `issue_comment`: the runner is the owner's own PC.
- Tick finished ideas off ROADMAP.md by removing them.
- Run `cargo test --workspace` before committing. UK English.
