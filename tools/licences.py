"""Rewrites THIRD_PARTY_LICENSES.txt. Run from the repository root after changing dependencies."""
import glob, json, os, re, subprocess

def sh(c):
    return subprocess.run(c, shell=True, capture_output=True, text=True, check=True).stdout

# The Windows app, then SongLight Box.
tree = sh("cargo tree -p songlight --target x86_64-pc-windows-gnu -e normal --prefix none -f {p}") + "\n" + sh(
    "cargo tree -p songlight --target x86_64-unknown-linux-musl --no-default-features --features box -e normal --prefix none -f {p}")
want = {tuple(l.split()[:2]) for l in tree.splitlines() if l.strip()}
texts, head, bare = {}, [], []
for p in sorted(json.loads(sh("cargo metadata --format-version 1"))["packages"], key=lambda p: p["name"]):
    if (p["name"], "v" + p["version"]) not in want or p["name"] == "songlight":
        continue
    folder = os.path.dirname(p["manifest_path"])
    head.append(f"{p['name']} {p['version']}: {p['license'] or 'see licence file'}")
    files = [os.path.join(r, f) for r, _, fs in os.walk(folder) for f in sorted(fs)
             if re.match(r"(?i)(licen[sc]e|copying|notice|ofl|ufl)", f) and not f.endswith((".rs", ".html"))]
    if not files:
        assert "MIT" in p["license"], p["name"]
        bare.append(p["name"])
    for f in files:
        texts.setdefault(open(f, errors="replace").read().strip().replace("\r\n", "\n"), []).append(p["name"])
mit = open("LICENSE").read().split("\n\n", 2)[2].strip()
texts["MIT License\n\nCopyright (c) Emil Ernerfeldt and the egui contributors\nCopyright (c) The AccessKit Authors\n"
      "Copyright (c) The profiling contributors\nand the authors of the packages named above\n\n" + mit] = bare
head.append("musl libc (in SongLight Box): MIT")
texts["Copyright (c) 2005-2020 Rich Felker, et al.\n\n" + mit] = ["musl libc"]
bar = "=" * 78
out = ("SongLight includes the open source software below. Each part keeps its own licence.\n"
       "Project pages are at https://crates.io/crates/<name>\n\n" + "\n".join(head) + "\n")
for text, names in texts.items():
    out += f"\n{bar}\nUsed by: {', '.join(sorted(set(names)))}\n{bar}\n\n{text}\n"
open("THIRD_PARTY_LICENSES.txt", "w", newline="\n").write(out)
print(len(head), "packages; no licence file in:", ", ".join(bare))
