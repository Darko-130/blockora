#!/usr/bin/env python3
"""Sammelt die Lizenztexte aller Rust-Bibliotheken, die im Programm stecken."""
import json, pathlib, subprocess, sys

target = (sys.argv[1:] or ["x86_64-unknown-linux-gnu"])[0]
run = lambda *a: subprocess.run(["cargo", *a], check=True, capture_output=True, text=True).stdout
tree = run("tree", "--locked", "-p", "blockora", "--target", target, "-e", "normal", "--prefix", "none", "-f", "{p}")
used = {tuple(line.split()[:2]) for line in tree.splitlines() if line.strip()}
meta = json.loads(run("metadata", "--locked", "--format-version", "1", "--filter-platform", target))
texts = {}
print("Blockora nutzt diese Bibliotheken / Blockora uses these libraries:\n")
for p in sorted(meta["packages"], key=lambda p: p["name"]):
    if (p["name"], "v" + p["version"]) not in used or p["source"] is None:
        continue
    print(f"{p['name']} {p['version']}  ({p['license'] or p['license_file']})  {p['repository'] or ''}")
    for f in sorted(pathlib.Path(p["manifest_path"]).parent.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "UNLICENSE")):
            texts.setdefault(f.read_text(errors="replace").strip(), []).append(p["name"])
for text, names in texts.items():
    print("\n" + "=" * 78 + "\n" + ", ".join(dict.fromkeys(names)) + "\n" + "-" * 78 + "\n" + text)
if len(used) < 50:
    sys.exit("Zu wenige Bibliotheken gefunden")
