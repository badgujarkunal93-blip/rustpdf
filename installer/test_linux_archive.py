"""Test RustPDF's own release archive on Ubuntu 24.04 under an isolated Xvfb."""
import os
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import time


def install(archive, destination):
    with tarfile.open(archive, "r:gz") as package:
        package.extractall(destination, filter="data")
    for name in ("rustpdf", "README.md", "LICENSE", "lucide-LICENSE.txt", "zbus_xml-LICENSE-MIT"):
        path = destination / name
        if not path.is_file() or path.is_symlink() or not path.stat().st_size:
            raise RuntimeError(f"Invalid or missing file: {name}")
    binary = destination / "rustpdf"
    if not os.access(binary, os.X_OK):
        raise RuntimeError("Archive lost the executable bit")
    return binary


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def launch(binary, work, env, exercise=None):
    app = subprocess.Popen([binary], cwd=work, env=env)
    try:
        deadline = time.monotonic() + 30
        while time.monotonic() < deadline:
            if app.poll() is not None:
                raise RuntimeError(f"RustPDF exited before opening a window ({app.returncode})")
            result = subprocess.run(
                ["xdotool", "search", "--onlyvisible", "--all", "--pid", str(app.pid),
                 "--name", "^RustPDF"],
                capture_output=True, text=True, timeout=5,
            )
            if result.returncode == 0 and result.stdout.strip():
                window = result.stdout.splitlines()[0]
                break
            time.sleep(0.2)
        else:
            raise RuntimeError("No visible RustPDF window within 30 seconds")
        subprocess.run(["xdotool", "windowactivate", "--sync", window], check=True, timeout=10)
        if exercise:
            exercise()
            subprocess.run(["xdotool", "windowactivate", "--sync", window], check=True, timeout=10)
        subprocess.run(["xdotool", "key", "alt+F4"], check=True, timeout=5)
        if app.wait(timeout=15) != 0:
            raise RuntimeError(f"RustPDF exited abnormally ({app.returncode})")
    finally:
        stop(app)


def main(archive):
    with tempfile.TemporaryDirectory(prefix="rustpdf-linux-") as folder:
        work = Path(folder)
        binary = install(archive, work / "RustPDF installation")
        env = dict(os.environ, HOME=folder, RUSTPDF_CONFIG_DIR=str(work / "settings"),
                   LIBGL_ALWAYS_SOFTWARE="1", XDG_CONFIG_HOME=str(work / ".config"))
        env.pop("WAYLAND_DISPLAY", None)
        subprocess.run(["pdftoppm", "-v"], check=True, timeout=10)
        wm = subprocess.Popen(["openbox", "--sm-disable"], env=env, cwd=work)
        try:
            for phase in ("first launch", "relaunch"):
                launch(binary, work, env)
                print(f"RustPDF {phase} and clean shutdown passed")
        finally:
            stop(wm)


if __name__ == "__main__":
    main(Path(sys.argv[1]))
