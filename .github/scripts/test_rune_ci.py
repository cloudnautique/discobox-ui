import contextlib
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from rune_matrix import ALL_TARGETS, LINUX, MACOS, WINDOWS, git, package_targets, should_package, test_targets
from rune_snapshots import UNKNOWN_SCENE, capture


REPO = Path(__file__).resolve().parents[2]


class WorkflowTests(unittest.TestCase):
    def test_a_manual_dispatch_on_a_release_tag_never_publishes(self):
        text = (REPO / ".github/workflows/rune.yml").read_text()
        release = text[text.index("\n  release:"):]
        condition = next(line for line in release.splitlines() if line.strip().startswith("if:"))
        self.assertIn("github.event_name == 'push'", condition)

    def test_every_cargo_patch_is_used(self):
        self.assertNotIn("[[patch.unused]]", (REPO / "Cargo.lock").read_text())


class MatrixTests(unittest.TestCase):
    def setUp(self):
        repo = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.enterContext(contextlib.chdir(repo))
        git("init", "-qb", "main")
        git("config", "user.email", "ci@example.test")
        git("config", "user.name", "CI Fixture")
        self.write("src/native.rs", 'const NATIVE: bool = cfg!(target_os = "macos");')
        self.base = self.commit("base")
        git("switch", "-qc", "topic")

    def write(self, path, contents):
        file = Path(path)
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_text(contents)

    def commit(self, message):
        git("add", "-A")
        git("commit", "-qm", message)
        return git("rev-parse", "HEAD").decode().strip()

    def pr_targets(self):
        self.commit("topic")
        git("switch", "-q", "main")
        git("merge", "--no-ff", "-qm", "PR merge", "topic")
        return test_targets("pull_request", "refs/pull/1/merge", "", "HEAD")

    def test_docs_skip_matrix_but_main_pushes_still_package(self):
        self.write("README.md", "Readme")
        self.write("docs/config.example", "Documentation fixture")
        self.assertEqual(self.pr_targets(), [])
        self.assertEqual(test_targets("push", "refs/heads/main", self.base, "HEAD"), [])
        self.assertTrue(should_package("push", "refs/heads/main"))
        self.assertFalse(should_package("pull_request", "refs/pull/1/merge"))

    def test_generic_source_runs_linux_and_windows_on_prs(self):
        self.write("src/shared.rs", "const SHARED: bool = true;")
        self.assertEqual(self.pr_targets(), [LINUX, WINDOWS])
        self.assertEqual(test_targets("push", "refs/heads/main", self.base, "HEAD"), ALL_TARGETS)

    def test_stacked_prs_diff_against_their_own_base(self):
        # A PR based on another PR's branch: macOS code in the lower PR doesn't pull macOS into
        # the upper one, whose merge commit's first parent is the lower branch.
        self.write("src/lower.rs", '#[cfg(target_os = "macos")]\nfn native() {}')
        self.commit("lower")
        git("switch", "-qc", "upper")
        self.write("src/upper.rs", "const UPPER: bool = true;")
        self.commit("upper")
        git("switch", "-q", "topic")
        git("merge", "--no-ff", "-qm", "PR merge", "upper")
        self.assertEqual(test_targets("pull_request", "refs/pull/2/merge", "", "HEAD"), [LINUX, WINDOWS])

    def test_removing_macos_code_still_runs_macos(self):
        Path("src/native.rs").unlink()
        self.assertEqual(self.pr_targets(), ALL_TARGETS)

    def test_new_macos_code_runs_macos(self):
        self.write("src/new.rs", '#[cfg(\n    target_os = "macos"\n)]\nfn native() {}')
        self.assertEqual(self.pr_targets(), ALL_TARGETS)

    def test_toolchain_change_retests_all_platforms(self):
        self.write("rust-toolchain.toml", '[toolchain]\nchannel = "1.100.1"')
        self.assertEqual(self.pr_targets(), ALL_TARGETS)

    def test_tags_and_dispatch_for_all_platforms_test_and_package_all_platforms(self):
        for event, ref in [("push", "refs/tags/rune-v1"), ("workflow_dispatch", "refs/heads/topic")]:
            with self.subTest(event=event):
                self.assertEqual(test_targets(event, ref, "", "HEAD", "all"), ALL_TARGETS)
                self.assertEqual(package_targets(event, "all"), ALL_TARGETS)
                self.assertTrue(should_package(event, ref))

    def test_a_manual_run_tests_on_linux_and_packages_macos_alone_unless_asked_for_all(self):
        for platforms in ["", "macos"]:
            with self.subTest(platforms=platforms):
                self.assertEqual(test_targets("workflow_dispatch", "refs/heads/topic", "", "HEAD", platforms), [LINUX])
                self.assertEqual(package_targets("workflow_dispatch", platforms), [MACOS])
        # Other events ignore the input.
        self.assertEqual(package_targets("push"), ALL_TARGETS)
        self.assertEqual(test_targets("push", "refs/tags/rune-v1", "", "HEAD", "macos"), ALL_TARGETS)


class SnapshotTests(unittest.TestCase):
    def setUp(self):
        self.output = Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.rendered = []
        self.fail_status = 0
        self.probe_status = 2
        self.enterContext(patch("rune_snapshots.subprocess.check_output", side_effect=self.list_windows))
        self.enterContext(patch("rune_snapshots.subprocess.run", side_effect=self.run_binary))

    def check_demo(self, command, env):
        self.assertEqual(command[1], "--demo")
        self.assertNotIn("DISPLAY", env)
        self.assertNotIn("WAYLAND_DISPLAY", env)
        self.assertEqual(env["RUNE_SYSTEM_FONTS"], "off")
        self.assertEqual(env["LP_NUM_THREADS"], "1")

    def list_windows(self, command, *, text, env):
        self.check_demo(command, env)
        self.assertEqual(command[2:], ["--list-windows"])
        return "main\nsettings\n"

    def run_binary(self, command, *, env, check=False, **kwargs):
        self.check_demo(command, env)
        window = command[command.index("--window") + 1]
        scene = command[command.index("--scene") + 1]
        if scene == UNKNOWN_SCENE:
            scenes = "one, two" if window == "main" else "three"
            return subprocess.CompletedProcess(command, self.probe_status, stderr=f'no scene "{scene}"; scenes: {scenes}\n')
        self.assertTrue(check)
        self.assertIn("--settle", command)
        if self.fail_status:
            raise subprocess.CalledProcessError(self.fail_status, command)
        self.rendered.append((window, scene))
        image = Path(command[command.index("--snap") + 1])
        image.write_bytes(b"\x89PNG\r\n\x1a\n")

    def test_renders_every_advertised_scene_with_a_distinct_filename(self):
        with patch.dict(os.environ, DISPLAY=":0", WAYLAND_DISPLAY="wayland-0"):
            capture(Path("discobox"), self.output)
        self.assertCountEqual(self.rendered, [("main", "one"), ("main", "two"), ("settings", "three")])
        self.assertEqual({p.name for p in self.output.iterdir()}, {"main--one.png", "main--two.png", "settings--three.png"})

    def test_render_failure_fails_the_job(self):
        self.fail_status = 7
        with self.assertRaises(subprocess.CalledProcessError) as raised:
            capture(Path("discobox"), self.output)
        self.assertEqual(raised.exception.returncode, 7)

    def test_unexpected_probe_status_fails_before_rendering(self):
        self.probe_status = 1
        with self.assertRaisesRegex(RuntimeError, "Cannot list scenes for main"):
            capture(Path("discobox"), self.output)
        self.assertEqual(self.rendered, [])
