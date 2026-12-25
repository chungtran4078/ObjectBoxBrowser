"""Write THIRD_PARTY_LICENSES.txt, the licenses of everything that is built into the app.

Run it after a dependency changed. With --check it writes nothing and fails if the file is old.
"""

import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

from get_objectbox import VERSION

ROOT = Path(__file__).parent.parent
# One list for all systems, so that every installer has the same file.
TARGETS = [
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
]
LICENSE_FILE = re.compile(r"(licen[sc]e|copying|unlicense|copyright|notice)", re.I)

MIT = (ROOT / "LICENSE").read_text(encoding="utf-8").split("\n\n", 2)[2].strip()

WEBVIEW2 = """\
Copyright (C) Microsoft Corporation. All rights reserved.

Redistribution and use in source and binary forms, with or without
modification, are permitted provided that the following conditions are
met:

   * Redistributions of source code must retain the above copyright
notice, this list of conditions and the following disclaimer.
   * Redistributions in binary form must reproduce the above
copyright notice, this list of conditions and the following disclaimer
in the documentation and/or other materials provided with the
distribution.
   * The name of Microsoft Corporation, or the names of its contributors
may not be used to endorse or promote products derived from this
software without specific prior written permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS
"AS IS" AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT
LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR
A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT
OWNER OR CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL,
SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT
LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY
THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
(INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""


def run(*command):
    done = subprocess.run(command, cwd=ROOT, capture_output=True, encoding="utf-8")
    if done.returncode:
        sys.exit(f"{' '.join(command)}\n{done.stdout}{done.stderr}")
    return json.loads(done.stdout)


def crates():
    """Every crate that becomes part of the app, without those that only build or test it."""
    found = {}
    for target in TARGETS:
        data = run("cargo", "metadata", "--format-version=1", "--locked", "--filter-platform", target)
        packages = {p["id"]: p for p in data["packages"]}
        nodes = {n["id"]: n for n in data["resolve"]["nodes"]}
        waiting = [i for i, p in packages.items() if p["name"] == "objectbox-browser"]
        seen = set(waiting)
        while waiting:
            for dep in nodes[waiting.pop()]["deps"]:
                used = any(kind["kind"] is None for kind in dep["dep_kinds"])
                if used and dep["pkg"] not in seen:
                    seen.add(dep["pkg"])
                    waiting.append(dep["pkg"])
        found |= {i: packages[i] for i in seen if packages[i]["source"]}
    for p in found.values():
        yield {
            "name": p["name"],
            "version": p["version"],
            "license": p["license"].replace("/", " OR ").replace("  ", " "),
            "authors": [re.sub(r"\s*<.*?>", "", a) for a in p["authors"]],
            "source": f"https://crates.io/crates/{p['name']}/{p['version']}",
            "folder": Path(p["manifest_path"]).parent,
        }


def npm_packages():
    """Every package that the interface contains. pnpm.cmd is its name on Windows."""
    pnpm = "pnpm.cmd" if sys.platform == "win32" else "pnpm"
    for packages in run(pnpm, "licenses", "list", "--prod", "--json").values():
        for p in packages:
            for version, folder in zip(p["versions"], p["paths"], strict=True):
                yield {
                    "name": p["name"],
                    "version": version,
                    "license": p["license"],
                    "authors": [p["author"]] if p.get("author") else [],
                    "source": f"https://www.npmjs.com/package/{p['name']}/v/{version}",
                    "folder": Path(folder),
                }


def clean(text):
    lines = [line.rstrip() for line in text.replace("\f", "\n").splitlines()]
    return re.sub(r"\n{3,}", "\n\n", "\n".join(lines)).strip("\n")


def own_texts(package):
    """The license files of a package. Where it offers a choice that has MIT, only that one."""
    files = sorted(
        f
        for f in package["folder"].iterdir()
        if f.is_file() and LICENSE_FILE.match(f.name) and f.suffix.lower() not in (".spdx", ".rs", ".json", ".html")
    )
    notices = [f for f in files if re.match(r"notice|copyright", f.name, re.I)]
    files = [f for f in files if f not in notices]
    if " AND " not in package["license"]:
        files = [f for f in files if re.search(r"mit", f.name, re.I)] or files
    texts = [clean(f.read_text(encoding="utf-8", errors="replace")) for f in files]
    # A file that only names other files is not a license.
    if not any(len(text) > 500 for text in texts):
        return []
    return texts + [clean(f.read_text(encoding="utf-8", errors="replace")) for f in notices]


def standard_text(package, known):
    """The text for a package that comes without one: that of its license, with its authors."""
    names = ", ".join(package["authors"]) or f"the authors of {package['name']}"
    choices = re.split(r" OR ", package["license"])
    if "MIT" in choices:
        return f"MIT License\n\nCopyright (c) {names}\n\n{MIT}"
    for choice in choices:
        if choice in known:
            return known[choice]
    sys.exit(f"{package['name']} has no license text, and {package['license']} is not known.")


def third_party():
    packages = sorted([*crates(), *npm_packages()], key=lambda p: (p["name"].lower(), p["version"]))
    texts = {id(p): own_texts(p) for p in packages}
    # Texts of licenses that are the same for every project.
    known = {}
    for p in packages:
        if p["license"] in ("Apache-2.0", "MPL-2.0", "BSL-1.0", "BSD-3-Clause") and texts[id(p)]:
            known.setdefault(p["license"], texts[id(p)][0])
    for p in packages:
        if "Apache-2.0" in p["license"]:
            for text in texts[id(p)]:
                if "Apache License" in text and "END OF TERMS AND CONDITIONS" in text:
                    known.setdefault("Apache-2.0", text)

    users = defaultdict(list)
    for p in packages:
        for text in texts[id(p)] or [standard_text(p, known)]:
            users[text].append(f"{p['name']} {p['version']}")
    users[f"MIT License\n\nCopyright (c) The Rust Project Contributors\n\n{MIT}"].append("Rust standard library")
    users[WEBVIEW2].append("Microsoft WebView2 loader (only on Windows)")

    # From the archive of ObjectBox 6.0.0-rc2, because older ones came without it. ObjectBox writes it
    # for all of its programs, so it also names parts that this library does not have.
    notices = ROOT / "src-tauri" / "objectbox" / "THIRD-PARTY-NOTICES.txt"
    users[clean(notices.read_text(encoding="utf-8"))].append(f"ObjectBox library {VERSION}")

    line = "=" * 80
    out = [
        "Third-party software in ObjectBox Browser",
        "",
        "ObjectBox Browser itself is under the MIT License. It contains the software in",
        "this list, for which the licenses below apply. Some parts are only in the app",
        "for one system.",
        "",
        "The app also comes with the ObjectBox library, which writes changes to files. It is",
        "a separate file, is used without changes, and is not open source: Copyright",
        "ObjectBox Ltd. All rights reserved. The ObjectBox Binary License applies to it:",
        "https://objectbox.io/0209-ob-binary-license/. The software that it contains itself",
        "is listed below under its name.",
        "",
        "The source code of each package is at the address next to it. The packages under",
        "the Mozilla Public License 2.0 (MPL-2.0) are used without changes.",
        "",
        "SQLite is part of the app too. It is in the public domain.",
        "",
        line,
        "Packages",
        line,
        "",
    ]
    out += [f"{p['name']} {p['version']} ({p['license']})\n    {p['source']}" for p in packages]
    for text, names in sorted(users.items(), key=lambda item: item[1][0].lower()):
        out += ["", line, "License of:", *(f"  {name}" for name in names), line, "", text]
    print(f"{len(packages)} packages, {len(users)} texts", file=sys.stderr)
    return "\n".join(out) + "\n"


def main():
    path = ROOT / "THIRD_PARTY_LICENSES.txt"
    text = third_party()
    if path.exists() and path.read_text(encoding="utf-8") == text:
        return
    if "--check" in sys.argv[1:]:
        sys.exit(f"{path.name} is old. Run tools/make_licenses.py and commit the result.")
    path.write_text(text, encoding="utf-8", newline="\n")
    print(f"written: {path.name}")


if __name__ == "__main__":
    main()
