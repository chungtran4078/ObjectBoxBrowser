"""Generate a database of about 700 MB for performance checks: make_large.py <directory>."""

import json
import random
import sys
import uuid
from pathlib import Path

from objectbox import Bool, Date, Entity, Float64, Id, Index, Int32, Store, String

TASKS, ITEMS, BATCH = 120_000, 700_000, 10_000
START = 1_750_000_000_000
ACTIONS = ("SaveSettings", "CreateOrder", "SyncCatalog", "CloseDay", "Refund")


@Entity()
class Task:
    id = Id()
    uuid = String(index=Index())
    action = String()
    status = Int32()
    headers = String()
    request = String()
    created_at = Date(py_type=int)


@Entity()
class Item:
    id = Id()
    task_uuid = String()
    name = String()
    price = Float64()
    qty = Int32()
    done = Bool()


def put(box, count, make):
    for first in range(0, count, BATCH):
        box.put([make(i) for i in range(first, min(count, first + BATCH))])


def main():
    rng = random.Random(7)
    new_uuid = lambda: str(uuid.UUID(int=rng.getrandbits(128), version=4))
    uuids = [new_uuid() for _ in range(TASKS)]
    headers = json.dumps({"X-Client": "POS", "X-HASH": "h" * 600})
    requests = [
        json.dumps({"uuid": new_uuid(), "items": [{"sku": new_uuid(), "n": i} for i in range(55)]})
        for _ in range(300)
    ]
    directory = Path(sys.argv[1])
    directory.mkdir(parents=True, exist_ok=True)
    model = str(directory / "model.json")
    store = Store(directory=str(directory), model_json_file=model, max_db_size_in_kb=4 * 1024 * 1024)
    put(store.box(Task), TASKS, lambda i: Task(
        uuid=uuids[i], action=ACTIONS[i % 5], status=200 if i % 97 else 500, headers=headers,
        request=requests[i % 300], created_at=START + i * 1000,
    ))
    put(store.box(Item), ITEMS, lambda i: Item(
        task_uuid=uuids[i * 7919 % TASKS], name=f"Món số {i % 5000}", price=(i % 1000) / 4,
        qty=i % 9, done=i % 3 == 0,
    ))
    store.close()


if __name__ == "__main__":
    main()
