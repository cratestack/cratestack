#!/usr/bin/env python3
"""Compares the Rust reader with the reference reader on random bodies.

A person runs this; it is not part of `cargo test`. Both readers get the same
bodies. They must accept and refuse the same ones, with the same status, and
an accepted body must be written again byte for byte by both.

    cargo build --release -p cratestack-codec-packed --examples
    python3 -I crates/cratestack-codec-packed/tools/differential.py \\
        --reference DIR_WITH_packed.py \\
        --verdict target/release/examples/verdict \\
        --count 200000 --seed 1

`--reference` is the directory that holds `packed.py`, the reference codec of
the format (standard library only). Where the two readers disagree the script
prints the first cases and exits with 1.

Bodies come from three sources: values made for each shape of the test
vectors and written by the reference writer (then left alone, or changed in
a few bytes), the bodies of the test vectors changed in a few bytes, and
random bytes that lean toward the bytes a reader stops at (0, 1, 0x7f, 0x80,
0xff). The shapes are the ones in `tests/vectors/vectors.json`.
"""
import argparse
import hashlib
import importlib.util
import json
import math
import os
import random
import subprocess
import sys
import tempfile
import uuid

sys.dont_write_bytecode = True


def load_reference(directory):
    spec = importlib.util.spec_from_file_location("packed", os.path.join(directory, "packed.py"))
    module = importlib.util.module_from_spec(spec)
    sys.modules["packed"] = module
    spec.loader.exec_module(module)
    return module


def build_shape(P, entry):
    """A shape from its canonical text alone, with the numbers of its open enums."""
    return P.from_canonical(entry["canonical"], entry["open"])


# ---------------------------------------------------------------- values for the reference writer

ALPHABET = ["a", "b", "z", "\u00e9", "\u00df", "\u6f22", "\U0001f600", " ", '"', "\\", "\n", "0"]


def text(rng):
    return "".join(rng.choice(ALPHABET) for _ in range(rng.randrange(6)))


def json_value(rng, depth=0):
    kinds = 5 if depth > 3 else 8
    k = rng.randrange(kinds)
    if k == 0:
        return rng.random() < 0.5
    if k == 1:
        return rng.randrange(-(2**63), 2**63)
    if k == 2:
        return rng.randrange(30)
    if k == 3:
        return text(rng)
    if k == 4:
        return rng.choice([0.5, -0.0, 1e300, 2.0])
    if k == 5:
        return [json_value(rng, depth + 1) for _ in range(rng.randrange(3))]
    if k == 6:
        return {"k%d%s" % (i, text(rng)): json_value(rng, depth + 1) for i in range(rng.randrange(3))}
    return None


def decimal_text(rng):
    scale = rng.randrange(29)
    m = rng.choice([0, 1, 2**96 - 1, rng.randrange(2**96), rng.randrange(10**6)])
    digits = str(m).rjust(scale + 1, "0")
    sign = "-" if rng.random() < 0.3 and m else ""
    return sign + (digits[:-scale] + "." + digits[-scale:] if scale else digits)


def date_text(P, rng):
    seconds = rng.choice([253402300799, -377705116800, rng.randrange(2_000_000_000), rng.randrange(-250_000_000_000, 250_000_000_000)])
    nanos = rng.choice([0, rng.randrange(10**6) * 1000, rng.randrange(10**9)])
    return P.time_text(seconds * 10**9 + nanos)


def scalar(P, rng, kind, node):
    if kind == "Boolean":
        return rng.random() < 0.5
    if kind in ("Int", "BigInt"):
        if node != kind:
            half = 1 << node[1] - 1
            return rng.randrange(-half, half)
        return rng.choice([0, 1, -1, 63, 64, 2**63 - 1, -(2**63), rng.randrange(-(2**63), 2**63)])
    if kind == "Float":
        return rng.choice([0.0, -0.0, 1.5, math.inf, math.nan, 5e-324, rng.uniform(-1e9, 1e9)])
    if kind == "Decimal":
        return decimal_text(rng)
    if kind == "DateTime":
        return date_text(P, rng)
    if kind == "Uuid":
        return str(uuid.UUID(bytes=rng.randbytes(16)))
    if kind == "String":
        return text(rng)
    if kind == "Cuid":
        return "c" + "".join(rng.choice("az09") for _ in range(1 + rng.randrange(8)))
    if kind in ("Bytes", "Geography", "Geometry"):
        return rng.randbytes(rng.randrange(5))
    if kind == "Json":
        v = json_value(rng)
        return 0 if v is None else v
    if kind == "Vector":
        return [rng.choice([0.0, 1.5, -2.0, math.nan]) for _ in range(node[1])]
    if node[1] == "open":
        return rng.randrange(40)
    return rng.choice([x[0] if isinstance(x, list) else x for x in node[1]]) if node[1] else None


def value(P, s, node, rng, depth=0, sel=None):
    kind = node if isinstance(node, str) else node[0]
    if kind == "opt" or kind == "one":
        return None if depth > 6 or rng.random() < 0.4 else value(P, s, node[1] if kind == "opt" else ["model", node[1]], rng, depth + 1, sel)
    if kind == "apart":
        return value(P, s, node[1], rng, depth, sel)
    if kind == "patch":
        if rng.random() < 0.3:
            return P.UNTOUCHED
        if node[1][0] == "opt":
            return None if rng.random() < 0.3 else value(P, s, node[1][1], rng, depth + 1, sel)
        return value(P, s, node[1], rng, depth + 1, sel)
    if kind in ("list", "many"):
        inner = node[1] if kind == "list" else ["model", node[1]]
        return items(P, s, inner, rng, depth, sel=sel)
    if kind in ("struct", "model"):
        return {n: value(P, s, t, rng, depth + 1, inner) for n, t, inner in P.members(s, node if kind == "struct" else ["model", node[1]], sel)}
    return scalar(P, rng, kind, node)


def selection(P, s, i, rng, level=0):
    """A random selection of the model that is struct i: some fields, some relations, a few levels down."""
    fields, relations = s.structs[i]
    sel = {"fields": [n for n, _ in fields if rng.random() < 0.5], "include": {}}
    for n, t in relations:
        if level < 3 and rng.random() < 0.5:
            sel["include"][n] = selection(P, s, P.relation(t), rng, level + 1)
    return sel


def items(P, s, inner, rng, depth, n=None, sel=None):
    n = rng.choice([0, 1, 2, 3, 5, 9]) if n is None else n
    if depth > 5:
        n = min(n, 1)
    out = []
    for i in range(n):
        if i == 0:
            out.append(value(P, s, inner, rng, depth + 1, sel))
        elif inner[0] in ("struct", "model") and isinstance(out[0], dict):
            base = out[0]
            out.append({name: value(P, s, t, rng, depth + 1, sub) if rng.random() < 0.25 else base[name] for name, t, sub in P.members(s, inner, sel)})
        else:
            out.append(out[0] if rng.random() < 0.5 else value(P, s, inner, rng, depth + 1, sel))
    return out


# ---------------------------------------------------------------- bodies

def mutate(rng, body):
    b = bytearray(body)
    for _ in range(1 + rng.randrange(3)):
        k = rng.randrange(7)
        if k == 0 and b:
            b[rng.randrange(len(b))] ^= 1 << rng.randrange(8)
        elif k == 1 and b:
            b[rng.randrange(len(b))] = rng.randrange(256)
        elif k == 2 and b:
            del b[rng.randrange(len(b)):]
        elif k == 3:
            b.append(rng.randrange(256))
        elif k == 4 and b:
            del b[rng.randrange(len(b))]
        elif k == 5:
            b.insert(rng.randrange(len(b) + 1), rng.choice([0, 1, 2, 0x7F, 0x80, 0xFF]))
        elif k == 6 and b:
            i, j = rng.randrange(len(b)), rng.randrange(len(b))
            b[i], b[j] = b[j], b[i]
    return bytes(b)


def noise(rng):
    return bytes(rng.choice([0, 0, 1, 1, 2, 3, 0x7F, 0x80, 0xFF, rng.randrange(256)]) for _ in range(rng.randrange(40)))


def valid_body(P, s, side, rng):
    if side == "request":
        return P.body_of(P.write_request(s, value(P, s, s.request, rng)))
    sel = chosen(P, s, rng)
    if side == "answer":
        return P.body_of(P.write_answer(s, value(P, s, P.answer_node(s), rng, 0, sel), sel))
    inner = P.item_node(s)
    rows = items(P, s, inner, rng, 0, n=1 + rng.randrange(5), sel=sel)
    return P.body_of(P.write_block(s, rows, sel))


def chosen(P, s, rng):
    """A selection for an answer that can be cut down, now and then; never one of everything."""
    if not s.selectable or rng.random() < 0.4:
        return None
    sel = selection(P, s, s.model, rng)
    return None if not sel["include"] and len(sel["fields"]) == len(s.structs[s.model][0]) else sel


def batch_case(P, shapes, rng):
    """A batch request that the reference writes: two to four groups of calls, now and then with keys."""
    pool = [i for i, x in enumerate(shapes) if x.request is not None and not x.streamed]
    ids = []
    for _ in range(1 + rng.randrange(4)):
        ids.append(rng.choice([i for i in pool if not ids or i != ids[-1]] or pool))
    groups, total = [], 0
    for i in ids:
        x = shapes[i]
        calls = []
        for _ in range(1 + rng.randrange(3)):
            key = rng.choice([None, None, str(uuid.UUID(bytes=rng.randbytes(16))), "order-%d" % rng.randrange(99), "x y"])
            calls.append((value(P, x, x.request, rng), key))
        groups.append((x, calls))
        total += len(calls)
    if total < 2:
        raise ValueError("a batch holds two calls")
    served = sorted(set(ids) | ({rng.choice(range(len(shapes)))} if rng.random() < 0.3 else set()))
    must = [rng.choice(ids)] if rng.random() < 0.2 else []
    case = {"side": "batch request", "served": served, "signed": not must or rng.random() < 0.5, "must_sign": must}
    return case, P.write_batch(groups)[0]


def batch_answer_case(P, shapes, rng):
    """A batch answer: each call a value, a value with its own selection, or a failure."""
    pool = [i for i, x in enumerate(shapes) if not x.streamed]
    groups, asked = [], []
    for _ in range(1 + rng.randrange(3)):
        i = rng.choice(pool)
        x = shapes[i]
        row = []
        for _ in range(1 + rng.randrange(3)):
            r = rng.random()
            if r < 0.25:
                row.append(P.Failed("internal", text(rng) or "boom"))
                continue
            sel = chosen(P, x, rng)
            v = value(P, x, P.answer_node(x), rng, 0, sel)
            row.append(v if sel is None else P.Selected(sel, v))
        groups.append((x, row))
        asked.append([i, len(row)])
    return {"side": "batch answer", "asked": asked}, P.body_of(P.write_batch_answer(groups))


# ---------------------------------------------------------------- the two verdicts

def reference_verdict(P, shapes, case, body):
    side = case["side"]
    try:
        if side == "batch request":
            served = [shapes[i] for i in case["served"]]
            must = {shapes[i].key for i in case["must_sign"]}
            groups = P.read_batch(served, body, case["signed"], must)
            status = []
            by_prefix = {x.prefix: x for x in served}
            for prefix, n, calls in groups:
                if calls is None:
                    status += ["426"] * n
                    continue
                status += [str(c.status) if isinstance(c, P.Refused) else "ok" for c in calls]
            if any(x != "ok" for x in status):
                return "calls " + ",".join(status)
            again = P.write_batch([(by_prefix[p], c) for p, _, c in groups])[0]
        elif side == "batch answer":
            asked = [(None if i is None else shapes[i], n) for i, n in case["asked"]]
            rows = P.read_batch_answer(asked, body)
            again = P.body_of(P.write_batch_answer([(s, a) for (s, _), a in zip(asked, rows)]))
        else:
            s = shapes[case["shape"]]
            if side == "request":
                again = P.body_of(P.write_request(s, P.read_request(s, body)))
            elif side == "answer":
                mark = P.get_mark(s, P.Reader(body))
                again = P.body_of(P.write_answer(s, P.read_answer(s, body), mark))
            else:
                mark = P.get_mark(s, P.Reader(body))
                again = P.body_of(P.write_block(s, P.read_block(s, body), mark))
    except P.Refused as e:
        return "refused %d" % e.status
    except Exception as e:  # the reference itself fell over: not a verdict
        return "reference crashed: %s" % type(e).__name__
    return "ok" if again == body else "unstable"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--reference", required=True, help="the directory of packed.py")
    ap.add_argument("--verdict", required=True, help="the built example `verdict`")
    ap.add_argument("--vectors", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "tests", "vectors", "vectors.json"))
    ap.add_argument("--count", type=int, default=200_000)
    ap.add_argument("--seed", type=int, default=1)
    args = ap.parse_args()
    P = load_reference(args.reference)
    rng = random.Random(args.seed)
    data = json.load(open(args.vectors))

    table, index = [], {}

    def shape_index(entry):
        # A shape without its sets: a server that knows the even numbers below 40.
        known = entry.get("open", [list(range(0, 40, 2))] * entry["canonical"].count('["enum","open"]'))
        key = (entry["canonical"], json.dumps(known))
        if key not in index:
            index[key] = len(table)
            table.append({"canonical": entry["canonical"], "open": known})
        return index[key]

    seeds = []  # (case without hex, body)
    for section in ("vectors", "counterexamples"):
        for e in data[section]:
            side = e["side"]
            ids = {x["key"]: shape_index(x) for x in e["shapes"]}
            if side == "stream":
                continue
            if side == "batch request":
                seeds.append(({"side": side, "served": list(ids.values()), "signed": e.get("signed", True),
                               "must_sign": [ids[k] for k in e.get("must_sign", []) if k in ids]}, bytes.fromhex(e["hex"])))
            elif side == "batch answer":
                seeds.append(({"side": side, "asked": [[ids.get(k), n] for k, n in e["asked"]]}, bytes.fromhex(e["hex"])))
            else:
                seeds.append(({"side": side, "shape": ids[e["op"]]}, bytes.fromhex(e["hex"])))
    for e in data["shapes"]:
        shape_index(e)
    shapes = [build_shape(P, t) for t in table]
    # Shapes that can make a value of their own, by side.
    makers = [(i, side) for i, s in enumerate(shapes) for side in ("request", "answer", "block")
              if not (side == "request" and not s.request) and not (side == "block" and s.kind in ("unary",) and False)]

    cases = []
    while len(cases) < args.count:
        r = rng.random()
        if r < 0.08:
            try:
                case, body = batch_case(P, shapes, rng) if rng.random() < 0.6 else batch_answer_case(P, shapes, rng)
            except (P.Refused, ValueError, KeyError, IndexError, TypeError, AttributeError):
                continue
            if rng.random() < 0.7:
                body = mutate(rng, body)
        elif r < 0.5:
            i, side = rng.choice(makers)
            try:
                body = valid_body(P, shapes[i], side, rng)
            except (P.Refused, ValueError, KeyError, IndexError, TypeError, AttributeError):
                body = noise(rng)
            case = {"side": side, "shape": i}
            if rng.random() < 0.8:
                body = mutate(rng, body)
        elif r < 0.78:
            case, body = rng.choice(seeds)
            case = dict(case)
            body = mutate(rng, body) if rng.random() < 0.9 else body
        else:
            i, side = rng.choice(makers)
            case, body = {"side": side, "shape": i}, noise(rng)
        case["hex"] = body.hex()
        cases.append(case)

    with tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False) as f:
        f.write(json.dumps(table) + "\n")
        f.writelines(json.dumps(c) + "\n" for c in cases)
        path = f.name
    try:
        with open(path) as stdin:
            out = subprocess.run([args.verdict], stdin=stdin, capture_output=True, text=True, check=True).stdout.splitlines()
    finally:
        os.unlink(path)
    assert len(out) == len(cases), (len(out), len(cases))

    tally, wrong, crashed = {}, [], 0
    for case, rust in zip(cases, out):
        ref = reference_verdict(P, shapes, case, bytes.fromhex(case["hex"]))
        if ref.startswith("reference crashed"):
            crashed += 1
            continue
        kind = "ok, " + case["side"] if ref == "ok" else "unstable" if ref == "unstable" else ref.split(" ")[0] + (" " + ref.split(" ")[1] if ref.startswith("refused") else "")
        tally[kind] = tally.get(kind, 0) + 1
        if ref != rust:
            wrong.append((case, ref, rust))
    print("bodies:", len(cases), " seed:", args.seed)
    for k in sorted(tally):
        print("  %-14s %d" % (k, tally[k]))
    print("  reference crashed (left out): %d" % crashed)
    print("disagreements:", len(wrong))
    for case, ref, rust in wrong[:20]:
        shown = {k: v for k, v in case.items() if k != "hex"}
        print("  ", shown, case["hex"][:120], "| reference:", ref, "| rust:", rust)
    sys.exit(1 if wrong else 0)


if __name__ == "__main__":
    main()
