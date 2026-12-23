"""Compare every value with the official ObjectBox Admin: compare_admin.py <data.mdb>.

Needs Docker. Works on a copy inside its own container; the file itself is only read.
"""

import base64
import json
import math
import subprocess
import sys
import time
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OBXQ = ROOT / "target/release/examples/obxq"
CONTAINER, PORT = "obx-browser-compare", 18099
BYTES, FLEX, VECTORS = 23, 13, {22, *range(24, 33)}


def docker(*args):
    subprocess.run(["docker", *args], check=True, capture_output=True)


def request(path, token=None, data=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(f"http://127.0.0.1:{PORT}/api/{path}", data=data, headers=headers)
    with urllib.request.urlopen(req, timeout=30) as response:
        return json.load(response)


def connect():
    for _ in range(40):
        try:
            return request("v2/sessions", data=b"{}")
        except OSError:
            time.sleep(0.5)
    sys.exit("ObjectBox Admin did not start")


def column(prop):
    name = '"' + prop["name"].replace('"', '""') + '"'
    if prop["type"] in (BYTES, FLEX):
        return f"hex({name})"
    return f"json({name})" if prop["type"] in VECTORS else name


def our_rows(path, entities):
    queries = [
        f'SELECT json_array({", ".join(map(column, e["properties"]))}) FROM "{e["name"]}" ORDER BY rowid'
        for e in entities
    ]
    result = subprocess.run([OBXQ, path, *queries], capture_output=True, text=True, check=True)
    lines = iter(result.stdout.splitlines())
    counts = [int(line.split()[0]) for line in result.stderr.splitlines() if " rows, " in line]
    return [[json.loads(next(lines)) for _ in range(count)] for count in counts]


def same(kind, theirs, ours):
    if kind in (BYTES, FLEX):
        return base64.b64decode(theirs or "").hex().upper() == (ours or "")
    if isinstance(theirs, float) or isinstance(ours, float):
        # Admin prints 15 significant digits.
        return None not in (theirs, ours) and math.isclose(theirs, ours, rel_tol=1e-14)
    return theirs == ours


def main():
    path = sys.argv[1]
    try:
        docker("create", "--name", CONTAINER, "-u", "0:0", "-p", f"127.0.0.1:{PORT}:8081",
               "objectboxio/admin:latest")
        docker("cp", path, f"{CONTAINER}:/db/data.mdb")
        docker("start", CONTAINER)
        token = connect()
        entities = request("schema", token)["data"]["entityTypes"]
        cells, different = 0, []
        for entity, ours in zip(entities, our_rows(path, entities), strict=True):
            query = f"query?entity_name={entity['name']}&offset=0&limit=1000000"
            theirs = request(query, token)["data"]["objects"]
            if len(ours) != len(theirs):
                different.append(f"{entity['name']}: {len(theirs)} rows in Admin, {len(ours)} here")
            for row, (a, b) in enumerate(zip(theirs, ours)):
                for prop, x, y in zip(entity["properties"], a, b, strict=True):
                    cells += 1
                    if not same(prop["type"], x, y):
                        different.append(f"{entity['name']}.{prop['name']} row {row}")
        print(f"{len(entities)} entities, {cells} values, {len(different)} different")
        print(*different[:20], sep="\n")
        sys.exit(bool(different))
    finally:
        subprocess.run(["docker", "rm", "-f", CONTAINER], capture_output=True)


if __name__ == "__main__":
    main()
