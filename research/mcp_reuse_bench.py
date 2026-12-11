"""Times `check` calls in one `rosfix mcp` session: cold, warm x2, after a YAML edit, after a
code edit. Edits append a comment line and are restored byte for byte afterwards."""
import json, subprocess, sys, time
from pathlib import Path

exe, ws = sys.argv[1], Path(sys.argv[2])


def pick(pred):
    for p in sorted(ws.rglob("*")):
        rel = p.relative_to(ws).as_posix()
        if "/." in "/" + rel or not p.is_file():
            continue
        if pred(rel):
            return p
    return None


yaml = pick(lambda r: "/config/" in r and r.endswith(".yaml")) or pick(lambda r: r.endswith(".yaml"))
code = pick(lambda r: "/src/" in r and r.endswith(".cpp")) or pick(lambda r: r.endswith(".py") and "/launch/" not in r)
proc = subprocess.Popen([exe, "mcp", str(ws), "--no-ros"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8")
n = 0


def rpc(method, params):
    global n
    n += 1
    proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n, "method": method, "params": params}) + "\n")
    proc.stdin.flush()
    return json.loads(proc.stdout.readline())


def check():
    t = time.perf_counter()
    r = rpc("tools/call", {"name": "check", "arguments": {}})
    ms = (time.perf_counter() - t) * 1000
    d = r["result"]["structuredContent"]["diagnostics"]
    return ms, sorted((x["rule"], x["file"] if "file" in x else json.dumps(x.get("location")), x["message"]) for x in d)


rpc("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "bench", "version": "0"}})
out = {"repo": ws.name, "yaml": str(yaml.relative_to(ws)), "code": str(code.relative_to(ws))}
saved = {p: p.read_bytes() for p in (yaml, code)}
try:
    out["cold"], base = check()
    w1, d1 = check()
    w2, d2 = check()
    out["warm"] = [w1, w2]
    out["warm_same"] = d1 == base and d2 == base
    yaml.write_bytes(saved[yaml] + b"\n# bench\n")
    out["after_yaml"], _ = check()
    code.write_bytes(saved[code] + (b"\n// bench\n" if code.suffix == ".cpp" else b"\n# bench\n"))
    out["after_code"], _ = check()
finally:
    for p, b in saved.items():
        p.write_bytes(b)
proc.stdin.close()
proc.wait()
print(json.dumps({k: (round(v) if isinstance(v, float) else [round(x) for x in v] if isinstance(v, list) else v) for k, v in out.items()}))
