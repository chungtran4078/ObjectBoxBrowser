"""Put the ObjectBox library where the app is built from, and print its path.

`pnpm tauri dev` and `pnpm tauri build` run this. The archive comes from ObjectBox's own release page
and stays in `target`, so that it is downloaded only once. To take another version, change it here with
the checksums, and run all tests that write.
"""

import hashlib
import io
import os
import platform
import sys
import tarfile
import urllib.request
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
VERSION = "5.3.2"
MAC = ("objectbox-macos-universal.zip", "libobjectbox.dylib",
       "680c598573ede04b9762565d48d4e161ad286f786f159abb8da89353bfa1d0bc")
ARCHIVES = {
    ("darwin", "aarch64"): MAC,
    ("darwin", "x86_64"): MAC,
    ("linux", "x86_64"): ("objectbox-linux-x64.tar.gz", "libobjectbox.so",
                          "6dbb5450c36dd11ee9074f16ecc61e79b45ff43c2082934601f3166b39c8a613"),
    ("linux", "aarch64"): ("objectbox-linux-aarch64.tar.gz", "libobjectbox.so",
                           "bdfbfbf4971057e11018ca6645697d8a40ebc7df56ccde63397cbb0e0609c0e8"),
    ("windows", "x86_64"): ("objectbox-windows-x64.zip", "objectbox.dll",
                            "57d7db013bbb46efe415307c9f3baf7564bdc40818ee1f1c42046f4241403d63"),
}


def target():
    """The system that is built for. Tauri names it, because it can be another one than this."""
    system = os.environ.get("TAURI_ENV_PLATFORM") or platform.system().lower()
    machine = (os.environ.get("TAURI_ENV_ARCH") or platform.machine()).lower()
    return system, {"arm64": "aarch64", "amd64": "x86_64"}.get(machine, machine)


def download(name, checksum):
    kept = ROOT / "target" / "objectbox" / VERSION / name
    if kept.exists():
        data = kept.read_bytes()
        if hashlib.sha256(data).hexdigest() == checksum:
            return data
    url = f"https://github.com/objectbox/objectbox-c/releases/download/v{VERSION}/{name}"
    print(f"downloading {url}", file=sys.stderr)
    with urllib.request.urlopen(url, timeout=60) as answer:
        data = answer.read()
    if hashlib.sha256(data).hexdigest() != checksum:
        sys.exit(f"{name} has another checksum than expected. It was not used.")
    kept.parent.mkdir(parents=True, exist_ok=True)
    kept.write_bytes(data)
    return data


def unpack(name, data, library):
    if name.endswith(".zip"):
        with zipfile.ZipFile(io.BytesIO(data)) as archive:
            return archive.read(f"lib/{library}")
    with tarfile.open(fileobj=io.BytesIO(data)) as archive:
        return archive.extractfile(f"lib/{library}").read()


def main():
    # Windows would end the line in a way that shells take as part of the path.
    sys.stdout.reconfigure(encoding="utf-8", newline="\n")
    if target() not in ARCHIVES:
        sys.exit(f"There is no ObjectBox library for {' '.join(target())} in this script.")
    name, library, checksum = ARCHIVES[target()]
    content = unpack(name, download(name, checksum), library)
    folder = ROOT / "src-tauri" / "objectbox"
    # Everything in the folder becomes part of the installer, so none may be left of another system.
    for other in {library for _, library, _ in ARCHIVES.values()} - {library}:
        (folder / other).unlink(missing_ok=True)
    path = folder / library
    # A new date would make Cargo build the app again.
    if not path.exists() or path.read_bytes() != content:
        path.write_bytes(content)
        path.chmod(0o755)
    print(path)


if __name__ == "__main__":
    main()
