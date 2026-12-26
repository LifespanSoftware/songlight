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
`.github/workflows/release.yml` to `windows-latest` avoids this risk entirely
(add a step that installs NSIS).

## 2. Install the tools

In PowerShell, on the runner PC:

```
winget install Git.Git GitHub.cli NSIS.NSIS Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--passive --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
```

Then open a new window and run `rustup default stable-x86_64-pc-windows-msvc`.

## 3. Add the runner

**Already have a Windows runner on the organisation?** It can do this job. Open
the organisation's **Settings > Actions > Runner groups**, choose its group, and:

- under repository access, include `songlight`
- tick **Allow public repositories**, which is off by default

It needs the labels `self-hosted`, `Windows` and `X64`, which GitHub adds by
itself. A runner shared with private projects deserves extra care: see step 1.

**Adding a new one:**

1. Open **Settings > Actions > Runners > New self-hosted runner**, choose Windows x64 and follow the commands there.
2. When it asks to run as a service, say yes and use **your own Windows account**. Rust is installed per person, so the default service account can't find it.
3. Restart the service after installing any tool, so it sees it.

Don't share the runner's token. It is only for that one setup.

## 4. Try it

Open **Actions > Release > Run workflow**. It also runs by itself at 22:41 UTC
every day. If the newest version is already released, it stops without doing
anything. If the PC is off, the run waits for up to a day.
