"""Capture each scene advertised by the Rune application's headless CLI."""

from concurrent.futures import ThreadPoolExecutor
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

SLUG = re.compile(r"[a-zA-Z0-9_-]+")
UNKNOWN_SCENE = "__rune_ci_list_scenes__"
SCENE_LIST = re.compile(rf'no scene "{UNKNOWN_SCENE}"; scenes: (.+)')


def names(values):
    if not values or any(not SLUG.fullmatch(value) for value in values) or len(set(values)) != len(values):
        raise ValueError(f"Invalid Rune window or scene list: {values!r}")
    return values


def capture(binary, output):
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as runtime:
        env = dict(
            os.environ,
            RUNE_SYSTEM_FONTS="off",
            LP_NUM_THREADS="1",
            XDG_RUNTIME_DIR=runtime,
            XDG_CONFIG_HOME=str(Path(runtime) / "config"),
        )
        env.pop("DISPLAY", None)
        env.pop("WAYLAND_DISPLAY", None)
        command = [str(binary.resolve()), "--demo"]
        windows = subprocess.check_output([*command, "--list-windows"], text=True, env=env)
        scenes = []
        for window in names(windows.splitlines()):
            window_command = [*command, "--window", window]
            probe = subprocess.run(
                [*window_command, "--scene", UNKNOWN_SCENE, "--snap", f"{runtime}/probe.png"],
                text=True, capture_output=True, env=env,
            )
            match = next(filter(None, map(SCENE_LIST.fullmatch, probe.stderr.splitlines())), None)
            if probe.returncode != 2 or not match:
                raise RuntimeError(f"Cannot list scenes for {window} (exit {probe.returncode}):\n{probe.stderr}")
            scenes.extend((window, scene) for scene in names(match[1].split(", ")))

        def render(scene_id):
            window, scene = scene_id
            image = output / f"{window}--{scene}.png"
            print(f"Rendering {window}/{scene}", flush=True)
            subprocess.run(
                [*command, "--window", window, "--snap", str(image), "--scene", scene, "--settle"],
                check=True, timeout=60, env=env,
            )
            with image.open("rb") as png:
                if png.read(8) != b"\x89PNG\r\n\x1a\n":
                    raise ValueError(f"Invalid PNG: {image}")

        # Run independent scenes on separate cores and let each Mesa process use one render thread.
        with ThreadPoolExecutor(max_workers=min(4, os.cpu_count() or 1)) as pool:
            for _ in pool.map(render, scenes):
                pass


if __name__ == "__main__":
    capture(Path(sys.argv[1]), Path(sys.argv[2]))
