"""Generate the test databases in fixtures/ with the official ObjectBox library.

Each <name>.mdb gets a <name>.json with the expected rows, in property order.
Names as arguments, such as `edit`, generate only these databases.
"""

import json
import random
import shutil
import sys
import tempfile
from pathlib import Path

import numpy as np
import objectbox.model.properties as p
from objectbox import Entity, Store, SyncEntity

OUT = Path(__file__).resolve().parent.parent / "fixtures"
WIDE_IDS = (1, 2, 2**31 + 5, 2**32 - 1, 2**32, 2**32 + 7, 2**40 + 1)


@Entity()
class Target:
    id = p.Id()
    name = p.String()


@Entity()
class AllTypes:
    id = p.Id(assignable=True)
    flag = p.Bool()
    i8 = p.Int8()
    i16 = p.Int16()
    i32 = p.Int32()
    i64 = p.Int64()
    f32 = p.Float32()
    f64 = p.Float64()
    day = p.Date(py_type=int)
    nano = p.DateNano(py_type=int)
    raw = p.Bytes()
    target_id = p.Relation(Target)
    text = p.String()
    flags = p.BoolVector()
    v16 = p.Int16Vector()
    v32 = p.Int32Vector()
    v64 = p.Int64Vector()
    vf = p.Float32Vector()
    vd = p.Float64Vector()


@Entity()
class Customer:
    id = p.Id()
    uuid = p.String()
    name = p.String()
    score = p.Float64()


@Entity()
class Invoice:
    id = p.Id()
    customer_uuid = p.String()
    qty = p.Int32()
    total = p.Float64()
    paid = p.Bool()
    created_at = p.Date(py_type=int)
    payload = p.String()


@Entity()
class Empty:
    id = p.Id()
    name = p.String()


# The entities for tests that change records. A model of their own keeps them out of the other files.
@Entity(model="edit")
class Team:
    id = p.Id()
    name = p.String()


@Entity(model="edit")
class Person:
    id = p.Id()
    email = p.String(unique=p.Unique())
    name = p.String(index=p.Index())
    age = p.Int32(index=p.Index())
    born = p.Date(py_type=int)
    team = p.Relation(Team)
    photo = p.Bytes()
    place = p.Float32Vector(index=p.HnswIndex(dimensions=2))


@Entity(model="edit")
class Device:
    id = p.Id(assignable=True)
    # Saving a second record with the same serial number deletes the first one.
    serial = p.String(unique=p.Unique(on_conflict=p.ConflictStrategy.REPLACE))
    note = p.String()


@SyncEntity()
@Entity(model="edit")
class Ticket:
    id = p.Id()
    title = p.String()


def open_store(directory, model="default"):
    # Without this, the library writes its model file next to this script.
    return Store(model=model, directory=directory, model_json_file=str(Path(directory) / "model.json"))


def save(name, store, directory, rows):
    store.close()
    shutil.copyfile(Path(directory) / "data.mdb", OUT / f"{name}.mdb")
    text = json.dumps(rows, ensure_ascii=False, separators=(",", ":"))
    (OUT / f"{name}.json").write_text(text, encoding="utf-8")


def make_types(directory):
    store = open_store(directory)
    target = store.box(Target).put(Target(name="target"))
    box, rows = store.box(AllTypes), []
    for i, oid in enumerate(WIDE_IDS):
        plain = dict(
            flag=i % 2 == 0, i8=-5, i16=-300, i32=-70000, i64=-(2**40) - i, f32=1.5, f64=2.25,
            day=1750000000123, nano=1750000000123456789, target_id=target,
            text="" if i == 1 else "Tiếng Việt ✓",
        )
        vectors = dict(
            flags=([True, False], np.bool_), v16=([-1, 2], np.int16), v32=([-3, 4], np.int32),
            v64=([-5, 2**40], np.int64), vf=([0.5, 1.5], np.float32), vd=([0.25], np.float64),
        )
        arrays = {k: np.array(v, dtype) for k, (v, dtype) in vectors.items()}
        box.put(AllTypes(id=oid, raw=b"\x00\x01\xff", **plain, **arrays))
        text = plain.pop("text")
        rows.append([oid, *list(plain.values())[:9], [0, 1, 255], target, text, *(v for v, _ in vectors.values())])
    # A record where everything optional is absent.
    box.put(AllTypes(id=3, **{k: None for k in ("text", "raw", "f64", "day", "vd")}))
    rows.append([3, False, 0, 0, 0, 0, 0.0, None, None, 0, None, 0, None, [], [], [], [], [], None])
    rows.sort()
    save("types", store, directory, {"Target": [[1, "target"]], "AllTypes": rows})


def make_shop(directory):
    rng = random.Random(7)
    store = open_store(directory)
    uuid = lambda: "%032x" % rng.getrandbits(128)
    customers = [
        [i + 1, uuid(), None if i % 10 == 9 else rng.choice(["An", "an", "Bình", "Chi"]), (i % 40) / 2]
        for i in range(200)
    ]
    store.box(Customer).put([Customer(uuid=u, name=n, score=s) for _, u, n, s in customers])
    invoices = []
    for i in range(3000):
        # Every 500th payload is long enough to need LMDB overflow pages.
        payload = json.dumps({"no": i, "pad": "x" * (9000 if i % 500 == 0 else 5)})
        owner = None if i % 13 == 0 else rng.choice(customers)[1]
        invoices.append([i + 1, owner, i % 9, (i % 1000) / 4, i % 3 == 0, 1750000000000 + i * 1000, payload])
    store.box(Invoice).put([
        Invoice(customer_uuid=c, qty=q, total=t, paid=b, created_at=d, payload=x)
        for _, c, q, t, b, d, x in invoices
    ])
    store.box(Empty)
    save("shop", store, directory, {"Customer": customers, "Invoice": invoices, "Empty": []})


def make_edit(directory):
    store = open_store(directory, "edit")
    teams = [[1, "Red"], [2, "Blue"]]
    store.box(Team).put([Team(name=name) for _, name in teams])
    people = []
    for i in range(20):
        people.append([
            i + 1, f"p{i + 1}@example.com", f"Person {i % 5}", 20 + i % 7, 1750000000000 + i,
            i % 3, [i, 255], [i / 2, 1.5],
        ])
    store.box(Person).put([
        Person(email=e, name=n, age=a, born=b, team=t, photo=bytes(x), place=np.array(v, np.float32))
        for _, e, n, a, b, t, x, v in people
    ])
    devices = [[1, "A1", "first"], [2, "B2", None]]
    store.box(Device).put([Device(serial=s, note=n) for _, s, n in devices])
    rows = {"Team": teams, "Person": people, "Device": devices, "Ticket": []}
    save("edit", store, directory, rows)


if __name__ == "__main__":
    OUT.mkdir(exist_ok=True)
    makers = {"types": make_types, "shop": make_shop, "edit": make_edit}
    for make in [makers[name] for name in sys.argv[1:] or makers]:
        with tempfile.TemporaryDirectory() as directory:
            make(directory)
    print(*sorted(f"{f.name} {f.stat().st_size}" for f in OUT.iterdir()), sep="\n")
