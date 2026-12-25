import json, re, sys
for path in sys.argv[1:]:
    text = open(path, encoding="utf-8").read()
    units = json.loads(re.search(r"UNIT_DATA = (\[.*?\]);\n", text, re.S).group(1))
    end = max(u["start"] + u["duration"] for u in units)
    kinds = {}
    for u in units:
        k = (u.get("mode"), re.sub(r'"[^"]*"', "", str(u.get("target"))))
        n, t = kinds.get(k, (0, 0)); kinds[k] = (n + 1, t + u["duration"])
    print("==", path, "wall", round(end), "sum", round(sum(u["duration"] for u in units)), "units", len(units))
    for k, (n, t) in sorted(kinds.items(), key=lambda x: -x[1][1])[:8]: print("  kind", k, n, round(t))
    for u in sorted(units, key=lambda u: -u["duration"])[:40]:
        print("  ", round(u["start"]), round(u["duration"], 1), u["name"], u["target"], "rmeta", u.get("rmeta_time"))
    alive = [sum(1 for u in units if u["start"] <= t < u["start"] + u["duration"]) for t in range(0, int(end), 10)]
    print("  parallel every 10 s:", alive)
