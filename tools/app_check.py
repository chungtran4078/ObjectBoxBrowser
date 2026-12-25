"""Use the real app and measure it: app_check.py <objectbox-browser> <data.mdb> [config.json].

The app must be built with `--features automation`. It gets its own data folder, so that the
history on this computer stays as it is. If the config names a value to edit, it also edits records,
but only in a copy of the file. It uses the ObjectBox library that comes with the app, or the one named
by the variable OBX_LIBRARY. On a locked screen the times are far too long.
"""

import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "app_check.js"


def webkit_helpers():
    """WebKit's helper processes on macOS. They are not children of the app."""
    if sys.platform != "darwin":
        return set()
    found = subprocess.run(["pgrep", "-f", "com.apple.WebKit"], capture_output=True, text=True)
    return set(found.stdout.split())


def footprint(pids):
    """Memory in MB as Activity Monitor shows it, by process name."""
    sizes = {}
    for pid in pids:
        info = subprocess.run(["footprint", "-p", pid], capture_output=True, text=True).stdout
        found = re.search(r"^(\S.*?) \[\d+\].*Footprint: ([\d.]+) ([KMG])B", info, re.M)
        if found:
            size = float(found[2]) * {"K": 1 / 1024, "M": 1, "G": 1024}[found[3]]
            sizes[found[1].split(".")[-1]] = round(size, 1)
    return sizes


def main():
    # Windows would use an encoding without most letters.
    sys.stdout.reconfigure(encoding="utf-8")
    app, database = sys.argv[1:3]
    config = json.loads(Path(sys.argv[3]).read_text(encoding="utf-8")) if len(sys.argv) > 3 else {}
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as home:
        library = os.environ.get("OBX_LIBRARY")
        if library:
            config["library"] = str(Path(library).resolve())
        if config.get("edit"):
            (Path(home) / "edited").mkdir()
            database = shutil.copy(database, Path(home) / "edited" / "data.mdb")
        script = Path(home) / "script.js"
        script.write_text(f"window.__check = {json.dumps(config)};\n" + SCRIPT.read_text(encoding="utf-8"), encoding="utf-8")
        (Path(home) / "Library").mkdir()
        env = {**os.environ, "OBX_SCRIPT": str(script), "HOME": home, "OBX_LANGUAGE": "en-US"}
        for name, folder in (("XDG_DATA_HOME", "data"), ("XDG_CACHE_HOME", "cache"),
                             ("APPDATA", "roaming"), ("LOCALAPPDATA", "local")):
            env[name] = str(Path(home) / folder)
            Path(env[name]).mkdir()
        before = webkit_helpers()
        start = time.perf_counter()
        process = subprocess.Popen([app, str(Path(database).resolve())], env=env, text=True,
                                   encoding="utf-8", stdout=subprocess.PIPE)
        stop = threading.Timer(240, process.kill)
        stop.start()
        first, peak, passed = None, {}, False
        for line in process.stdout:
            first = first or time.perf_counter() - start
            passed = passed or line.startswith("PASS")
            if line.startswith("{"):
                step = json.loads(line)
                print(f'{step["ms"]:>9.1f} ms  {step["step"]}  ({step.get("detail")})', flush=True)
            else:
                print(line.rstrip(), flush=True)
            if line.startswith(("{", "idle")) and sys.platform == "darwin":
                sizes = footprint([str(process.pid), *(webkit_helpers() - before)])
                total = round(sum(sizes.values()), 1)
                print(f"{'':12}  memory {total} MB {sizes}", flush=True)
                if total > sum(peak.values()):
                    peak = sizes
        code = process.wait()
        stop.cancel()
        print(f"start to first rows {first:.2f} s" if first else "no output")
        if peak:
            print(f"highest memory after a step {sum(peak.values()):.1f} MB")
        # The app can also end without an error before all steps are done.
        if code == 0 and not passed:
            sys.exit("FAIL the app ended too early")
        sys.exit(code)


if __name__ == "__main__":
    main()
