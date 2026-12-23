"""Check speed and memory on a large database: benchmark.py <data.mdb>. macOS only.

Each query runs on a fresh clone (cold file cache) and once more (warm).
"""

import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OBXQ = ROOT / "target/release/examples/obxq"
MAX_COLD_MS, MAX_MEMORY_MB = 5000, 100
QUERIES = {
    "open": "SELECT 1",
    "first rows": "SELECT id, action, substr(request, 1, 300) FROM Task ORDER BY id LIMIT 100",
    "last rows": "SELECT id, action, substr(request, 1, 300) FROM Task ORDER BY id DESC LIMIT 100",
    "filter": "SELECT count(*) FROM Task WHERE action = 'Refund'",
    "search text": "SELECT count(*) FROM Task WHERE request LIKE '%not there%'",
    "sort 700k": "SELECT count(*) FROM (SELECT * FROM Item ORDER BY price DESC, name LIMIT -1 OFFSET 0)",
    "group 700k": "SELECT count(*) FROM (SELECT name, sum(price) FROM Item GROUP BY name)",
    "join": "SELECT t.action, count(*), sum(i.price) FROM Item i "
    "JOIN Task t ON t.uuid = i.taskUuid GROUP BY 1",
}


def run(path, sql):
    command = ["/usr/bin/time", "-l", str(OBXQ), str(path), sql]
    result = subprocess.run(command, capture_output=True, text=True, timeout=60)
    if result.returncode:
        sys.exit(result.stderr)
    times = [float(t) for t in re.findall(r"([\d.]+) ms", result.stderr)]
    memory = int(re.search(r"(\d+)\s+peak memory footprint", result.stderr)[1])
    return sum(times), memory / 2**20


def main():
    failed = False
    print(f"{'query':12} {'cold ms':>9} {'warm ms':>9} {'MB':>7}")
    with tempfile.TemporaryDirectory(dir=Path(sys.argv[1]).parent) as directory:
        for number, (name, sql) in enumerate(QUERIES.items()):
            clone = Path(directory) / f"{number}.mdb"
            subprocess.run(["cp", "-c", sys.argv[1], clone], check=True)
            (cold, memory), (warm, _) = run(clone, sql), run(clone, sql)
            failed |= cold > MAX_COLD_MS or memory > MAX_MEMORY_MB
            print(f"{name:12} {cold:9.1f} {warm:9.1f} {memory:7.1f}")
    sys.exit("too slow or too much memory" if failed else 0)


if __name__ == "__main__":
    main()
