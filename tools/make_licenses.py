"""Write the license files that come with the app.

- THIRD_PARTY_LICENSES.txt: the licenses of everything that is built into the app.
- src-tauri/license.rtf: LICENSE for the window that macOS shows when it opens the installer.

Run it after a dependency changed. With --check it writes nothing and fails if a file is old.
"""

import json
import re
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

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

    line = "=" * 80
    out = [
        "Third-party software in ObjectBox Browser",
        "",
        "ObjectBox Browser itself is under the MIT License. It contains the software in",
        "this list, for which the licenses below apply. Some parts are only in the app",
        "for one system. The app does not contain the ObjectBox library.",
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


def installer_license():
    """LICENSE as RTF. For plain text, the installer of Tauri adds fixed styles, which make
    three letters of the name bold."""
    text = (ROOT / "LICENSE").read_text(encoding="utf-8").strip()
    assert text.isascii() and not set(text) & set("\\{}")
    # Lines break where the window ends, not where they do in LICENSE.
    paragraphs = [" ".join(p.split("\n")) for p in text.split("\n\n")]
    body = "\\par\\par\n".join(paragraphs)
    # In a larger size it does not fit, and the window then opens at the end of the text.
    return "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0\\fswiss Helvetica;}}\n\\f0\\fs22 " + body + "\n}\n"


def main():
    files = {
        ROOT / "THIRD_PARTY_LICENSES.txt": third_party(),
        ROOT / "src-tauri" / "license.rtf": installer_license(),
    }
    check = "--check" in sys.argv[1:]
    old = [path for path, text in files.items() if not path.exists() or path.read_text(encoding="utf-8") != text]
    for path in old:
        print(f"{'old' if check else 'written'}: {path.relative_to(ROOT).as_posix()}")
        if not check:
            path.write_text(files[path], encoding="utf-8", newline="\n")
    if check and old:
        sys.exit("Run tools/make_licenses.py and commit the result.")


if __name__ == "__main__":
    main()
