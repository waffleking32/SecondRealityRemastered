#!/usr/bin/env python3
"""Writes the licence notices of every crate linked into the player, for its release package.

usage: third-party-licenses.py OUT.txt [TARGET]

TARGET is a Rust target triple (default: the host's, from `rustc -vV`); only the dependencies
that target builds are listed. The crates' sources must be on disk (run after a build, or after
`cargo fetch`). For each crate the file gives its name, version, licence expression and
repository, then the text of each licence file the crate ships (LICENSE*, LICENCE*, COPYING*,
NOTICE*, UNLICENSE*, and its `license-file`; for a crate from a git workspace that ships none,
the workspace root's). A text that is byte for byte one already written is not repeated; the
entry names the crate that holds it.

Standard library only.
"""

import json
import os
import re
import subprocess
import sys

PLAYER = "remastered"
LICENCE_FILE = re.compile(r"^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE)", re.IGNORECASE)


def host_target():
    out = subprocess.run(["rustc", "-vV"], capture_output=True, text=True, check=True).stdout
    return next(l.split(":", 1)[1].strip() for l in out.splitlines() if l.startswith("host:"))


def linked_packages(meta):
    """The non-workspace packages reachable from the player by normal dependencies."""
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    members = set(meta["workspace_members"])
    start = next(p["id"] for p in meta["packages"] if p["name"] == PLAYER and p["id"] in members)
    seen, todo = {start}, [start]
    while todo:
        for dep in nodes[todo.pop()]["deps"]:
            normal = any(k["kind"] is None for k in dep["dep_kinds"])
            if normal and dep["pkg"] not in seen:
                seen.add(dep["pkg"])
                todo.append(dep["pkg"])
    found = [packages[i] for i in seen if i not in members]
    return sorted(found, key=lambda p: (p["name"], p["version"]))


def licence_files_in(root):
    names = sorted(f for f in os.listdir(root) if LICENCE_FILE.match(f))
    return [os.path.join(root, f) for f in names]


def workspace_root(root):
    """The nearest directory at or above `root` whose Cargo.toml has a [workspace] table."""
    while True:
        manifest = os.path.join(root, "Cargo.toml")
        if os.path.isfile(manifest):
            with open(manifest, encoding="utf-8") as f:
                if re.search(r"^\[workspace\]", f.read(), re.MULTILINE):
                    return root
        parent = os.path.dirname(root)
        if parent == root:
            return None
        root = parent


def licence_files(package):
    root = os.path.dirname(package["manifest_path"])
    paths = licence_files_in(root)
    if package.get("license_file"):
        extra = os.path.normpath(os.path.join(root, package["license_file"]))
        if extra not in paths and os.path.isfile(extra):
            paths.append(extra)
    # A crate of a git workspace (sr-audio, sr-assets, sr-engine) has its licence at the
    # checkout's root, not in its own directory.
    if not paths and (package.get("source") or "").startswith("git+"):
        top = workspace_root(root)
        if top:
            paths = licence_files_in(top)
    return [p for p in paths if os.path.isfile(p)]


def main():
    if len(sys.argv) not in (2, 3):
        sys.exit(__doc__)
    target = sys.argv[2] if len(sys.argv) == 3 else host_target()
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked", "--filter-platform", target],
            capture_output=True,
            text=True,
            check=True,
        ).stdout
    )
    packages = linked_packages(meta)
    written = {}
    missing = []
    out = [
        "Third-party licences",
        "",
        f"Second Reality Remastered ({target}) links the {len(packages)} crates below. Each",
        "entry gives the crate's licence and the licence texts it ships.",
        "",
    ]
    for p in packages:
        out += ["=" * 78, f"{p['name']} {p['version']}", f"Licence: {p.get('license') or '(none given)'}"]
        if p.get("repository"):
            out.append(f"Repository: {p['repository']}")
        files = licence_files(p)
        if not files:
            missing.append(p["name"])
            out.append("(The crate ships no licence file; its licence is the expression above.)")
        for path in files:
            with open(path, encoding="utf-8", errors="replace") as f:
                text = f.read().strip()
            name = os.path.basename(path)
            if text in written:
                out.append(f"{name}: the same text as {written[text]}'s.")
                continue
            written[text] = f"{p['name']} {p['version']} {name}"
            out += ["", f"--- {name} ---", "", text]
        out.append("")
    with open(sys.argv[1], "w", encoding="utf-8", newline="\n") as f:
        f.write("\n".join(out) + "\n")
    print(f"{sys.argv[1]}: {len(packages)} crates, {len(missing)} without a licence file", end="")
    print(f" ({', '.join(missing)})" if missing else "")


if __name__ == "__main__":
    main()
