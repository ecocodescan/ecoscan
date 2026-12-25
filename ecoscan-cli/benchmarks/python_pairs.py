"""Collect local CPU time per equivalent operation. No power model or network."""
import argparse
import json
import logging
import math
import platform
import re
import sqlite3
import time
from collections import deque


def concat(parts):
    text = ""
    for part in parts:
        text += part
    return text


def accumulate(n, materialize):
    total = 0
    for i in list(range(n)) if materialize else range(n):
        total += i
    return total


def append(items):
    out = []
    for i in items:
        out.append(i + 1)
    return out


def prepend(items, use_deque):
    out = deque() if use_deque else []
    for i in items:
        if use_deque:
            out.appendleft(i)
        else:
            out.insert(0, i)
    return sum(out)


def exceptions(items):
    count = 0
    for i in items:
        try:
            count += int(i)
        except ValueError:
            pass
    return count


def cases():
    for n in (1, 100, 5000):
        label = f"n={n}"
        items = tuple(range(n))
        words = ("a" * 30,) * n
        yield "GCI105", label + ",30 ASCII chars each", lambda: concat(words), lambda: "".join(words)
        for i, op in enumerate((len, sum, None, tuple, min, max, set), 1):
            if op:
                yield f"ES-PY-{i:02}", label, lambda: op(list(range(n))), lambda: op(range(n))
            else:
                yield "ES-PY-03", label, lambda: accumulate(n, True), lambda: accumulate(n, False)
        yield "GCI114", label, lambda: sum(items[i] for i in range(len(items))), lambda: sum(v for v in items)
        yield "GCI115", label, lambda: append(items), lambda: [x + 1 for x in items]
        yield "GCI404", label, lambda: sum([i*i for i in items]), lambda: sum(i*i for i in items)
        yield "GCI108", label, lambda: prepend(items, False), lambda: prepend(items, True)
        yield "GCI97", label, lambda: sum(x**2 for x in items), lambda: sum(x*x for x in items)
        yield "GCI620", label, lambda: sum(math.sqrt(17) + i for i in items), lambda: hoist(items)
        data = dict.fromkeys(items, 1)
        yield "GCI103", label, lambda: sum(k for k, _ in data.items()), lambda: sum(k for k in data)
        pattern = re.compile(r"^a+$")
        yield "ES-PY-14", label + ",warm regex cache", lambda: sum(bool(re.compile(r"^a+$").match(x)) for x in words), lambda: sum(bool(pattern.match(x)) for x in words)
        disabled = logging.getLogger("benchmark")
        disabled.setLevel(logging.WARNING)
        yield "GCI111", label + ",debug off", lambda: [disabled.debug(f"item {i}") for i in items], lambda: [disabled.debug("item %s", i) for i in items]
        invalid = tuple("x" if i % 2 else "1" for i in items)
        yield "GCI109", label + ",alternating 1 and x", lambda: exceptions(invalid), lambda: sum(int(x) for x in invalid if x.isdecimal())
        for point in (0, n):
            yield "ES-PY-15", label + f",target={point}", lambda: any([i == point for i in items]), lambda: any(i == point for i in items)
            yield "ES-PY-16", label + f",target={point}", lambda: all([i != point for i in items]), lambda: all(i != point for i in items)
    db = sqlite3.connect(":memory:")
    try:
        db.execute("create table t(id integer primary key, data text)")
        db.executemany("insert into t values (?,?)", ((i, "x"*100) for i in range(1, 10001)))
        for n in (1, 5, 10, 15, 20):
            ids = tuple(range(1, n+1))
            sql = "select data from t where id in (" + ",".join("?"*n) + ") order by id"
            yield "GCI72", f"{n} keyed reads, warm SQLite", lambda: [db.execute("select data from t where id=?", (i,)).fetchone() for i in ids], lambda: db.execute(sql, ids).fetchall()
        for n in (1, 100, 5000):
            yield "GCI74", f"{n} rows, extra 100 ASCII bytes, warm SQLite", lambda: [r[0] for r in db.execute("select * from t order by id limit ?", (n,))], lambda: [r[0] for r in db.execute("select id from t order by id limit ?", (n,))]
    finally:
        db.close()


def hoist(items):
    value = math.sqrt(17)
    return sum(value + i for i in items)


def timed(fn, count):
    start = time.process_time_ns()
    for _ in range(count):
        fn()
    return (time.process_time_ns() - start) / count


def collect():
    for rule, scenario, before, after in cases():
        if before() != after():
            raise ValueError(f"Different results for {rule} {scenario}")
        count = 1
        while count < 262144 and min(timed(before, count), timed(after, count)) * count < 2000000:
            if max(timed(before, count), timed(after, count)) * count > 20000000:
                break
            count *= 2
        pairs = []
        for i in range(8):
            order = (before, after) if i % 2 == 0 else (after, before)
            pair = [round(timed(fn, count), 3) for fn in order]
            pairs.append(pair if i % 2 == 0 else pair[::-1])
        yield dict(id=rule, language="python", input=scenario, batch=count, cpu_ns=pairs)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--cpu", required=True, help="CPU model for provenance")
    args = parser.parse_args()
    print(json.dumps(dict(hardware=args.cpu, runtime=platform.python_implementation() + " " + platform.python_version() + " / " + platform.system() + " " + platform.release() + " " + platform.machine() + " / SQLite " + sqlite3.sqlite_version,
                          protocol="python_pairs.py v1, single process, warm, 8 alternating pairs per case, process_time_ns divided by batch, synthetic inputs, CPU time only",
                          unit="function invocation", samples=list(collect()))))
