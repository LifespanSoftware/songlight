# Setting up the Windows runner

Releases are built on your own Windows PC by a GitHub self-hosted runner.

## 1. Keep strangers' code off the PC

This repository is public, so anyone can propose a change, including one that
adds a workflow aimed at your runner. Do this **before** adding the runner:

1. Open **Settings > Actions > General**.
2. Under the approval setting for pull requests from forks, choose **Require approval for all external contributors**, then save.
3. Never approve a run from someone you don't know without reading the change, especially anything in `.github` or `build.rs`.

A spare PC or a virtual machine with nothing private on it is safest. GitHub's
own Windows runners are free for public repositories, so changing `runs-on` in
`.github/workflows/release.yml` to `windows-latest` avoids this risk entirely.

## 2. Tools

The runner PC needs only Git and the GitHub CLI: `winget install Git.Git GitHub.cli`.

The first build downloads everything else (about 500 MB) into the runner's own
`_work/_tool/songlight-tools` folder. Each download is pinned and checked, and
nothing is installed on the PC. Delete that folder to remove it all. To move to
newer tools, change the versions and checksums in `toolkit.ps1`.

## 3. Add the runner

**Already have a Windows runner on the organisation?** It can do this job. Open
the organisation's **Settings > Actions > Runner groups**, choose its group, and:

- under repository access, include `songlight`
- tick **Allow public repositories**, which is off by default

It needs the labels `self-hosted`, `Windows` and `X64`, which GitHub adds by
itself. A runner shared with private projects deserves extra care: see step 1.

**Adding a new one:**

1. Open **Settings > Actions > Runners > New self-hosted runner**, choose Windows x64 and follow the commands there.
2. When it asks to run as a service, say yes. The default account is fine.
3. If you install a tool later, restart the service so it sees it.

Don't share the runner's token. It is only for that one setup.

## 4. The Android signing key

The Android app is built and tested on GitHub's machines, then signed on the
runner PC. The first release makes the key there, in `_work/_tool/songlight-signing`.
It never goes to GitHub.

**Copy that folder somewhere safe.** Phones only accept updates signed with the same
key, so losing it means everyone has to uninstall and start again. Anyone who has it
could make a fake update, so keep the copy private.

`android/certificate.txt` holds the key's public fingerprint. A release stops if the
app was signed with anything else.

## 5. Try it

Open **Actions > Release > Run workflow**. It also runs by itself at 22:41 UTC
every day. If the newest version is already released, it stops without doing
anything. If the PC is off, the run waits for up to a day.
