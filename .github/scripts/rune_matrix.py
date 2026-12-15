"""Choose the Rune test matrix from the files changed by this event."""

import json
import os
import re
import subprocess
import sys

LINUX = {"os": "ubuntu-24.04", "name": "linux-x86_64", "exe": "discobox"}
WINDOWS = {"os": "windows-latest", "name": "windows-x86_64", "exe": "discobox.exe"}
MACOS = {"os": "macos-latest", "name": "macos-arm64", "exe": "discobox"}
ALL_TARGETS = [LINUX, MACOS, WINDOWS]
MACOS_CONFIG = {
    "Cargo.toml", "Cargo.lock", "build.rs", "rust-toolchain.toml", ".github/workflows/rune.yml",
    "packaging/bundle-macos.sh", "packaging/Info.plist",
}
MACOS_CFG = r'(target_os\s*=\s*"macos"|target_vendor\s*=\s*"apple")'


def git(*args):
    return subprocess.check_output(["git", *args])


def should_package(event, ref):
    return event == "workflow_dispatch" or (
        event == "push" and (ref == "refs/heads/main" or ref.startswith("refs/tags/rune-v"))
    )


def macos_only(event, platforms):
    """A manual run asked for macOS alone (the default): the platform the app is tried on."""
    return event == "workflow_dispatch" and platforms != "all"


def package_targets(event, platforms=""):
    return [MACOS] if macos_only(event, platforms) else ALL_TARGETS


def test_targets(event, ref, before, head, platforms=""):
    if macos_only(event, platforms):
        # macOS arm64 runners are often not assigned at all, so the one macOS job of a manual
        # run is the package. The tests run on Linux.
        return [LINUX]
    if event == "pull_request":
        # Actions checks out the PR merge commit. Its first parent is the base.
        before = f"{head}^1"
    elif event != "push" or ref != "refs/heads/main" or not before.strip("0"):
        return ALL_TARGETS

    if subprocess.run(["git", "cat-file", "-e", before], capture_output=True).returncode:
        # A force push can leave the previous tip unavailable.
        return ALL_TARGETS
    changed = git("diff", "--name-only", "-z", "--no-renames", before, head).split(b"\0")
    build_paths = [
        path for path in map(os.fsdecode, changed)
        if path and not path.startswith("docs/") and not path.lower().endswith(".md")
    ]
    if not build_paths:
        return []
    if event != "pull_request":
        return ALL_TARGETS

    for path in build_paths:
        if path in MACOS_CONFIG or path.startswith(("assets/brand/", ".github/scripts/")):
            return ALL_TARGETS
        if path.startswith("src/") and path.endswith(".rs"):
            for rev in (before, head):
                files = git("ls-tree", "--name-only", "-r", rev, "--", f":(literal){path}")
                if files and re.search(MACOS_CFG, git("show", f"{rev}:{path}").decode()):
                    return ALL_TARGETS
    return [LINUX, WINDOWS]


if __name__ == "__main__":
    event, ref, before, head, *rest = sys.argv[1:]
    platforms = rest[0] if rest else ""
    targets = test_targets(event, ref, before, head, platforms)
    print(f"package={json.dumps(should_package(event, ref))}")
    print(f"build={json.dumps(bool(targets))}")
    print(f"test-matrix={json.dumps({'include': targets})}")
    print(f"package-matrix={json.dumps({'include': package_targets(event, platforms)})}")
