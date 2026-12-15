#!/bin/sh
# Checks the diagrams in docs/diagrams: each must be an SVG that draw.io can
# open again (its `content` attribute holds the diagram), drawn with plain
# text labels, and every Rust file it names must still exist.
# Usage: scripts/check-diagrams.sh [file.drawio.svg ...]
set -eu
cd "$(dirname "$0")/.."
[ "$#" -gt 0 ] || set -- docs/diagrams/*.drawio.svg
exec python3 -I - "$@" <<'PY'
import os
import re
import sys
import xml.etree.ElementTree as ET
from urllib.parse import unquote

def rust_file_exists(name):
    for root in ("src", "demo/src"):
        if "/" in name:
            if os.path.isfile(os.path.join(root, name)):
                return True
        else:
            for _, _, files in os.walk(root):
                if name in files:
                    return True
    return False

def check(path):
    problems = []
    try:
        svg = ET.parse(path).getroot()
    except ET.ParseError as e:
        return [f"not valid XML: {e}"]
    if svg.tag != "{http://www.w3.org/2000/svg}svg":
        problems.append("the root element is not <svg>")
    if any(el.tag.endswith("foreignObject") for el in svg.iter()):
        problems.append("contains foreignObject: use plain text labels (html=0)")
    content = svg.get("content")
    if not content:
        return problems + ["has no content attribute, so draw.io cannot open it"]
    try:
        mxfile = ET.fromstring(content)
    except ET.ParseError as e:
        return problems + [f"its content is not XML: {e}"]
    if mxfile.tag != "mxfile":
        return problems + ["its content is not an mxfile"]
    diagrams = mxfile.findall("diagram")
    if len(diagrams) != 1:
        problems.append(f"has {len(diagrams)} pages; draw one page per file")
    cells = mxfile.findall(".//mxCell")
    if not cells:
        problems.append("its diagram is compressed or empty; export it uncompressed")
    ids = {c.get("id") for c in cells}
    edges = [c for c in cells if c.get("edge") == "1"]
    if not any(c.get("source") in ids and c.get("target") in ids for c in edges):
        problems.append("has no edge connected at both ends")
    for c in cells:
        if "html=1" in (c.get("style") or ""):
            problems.append(f"cell {c.get('id')} has an HTML label")
    names = set()
    for c in cells:
        names.update(re.findall(r"[A-Za-z0-9_/]+\.rs\b", unquote(c.get("value") or "")))
    for name in sorted(names):
        if not rust_file_exists(name):
            problems.append(f"names {name}, which no longer exists")
    return problems

failed = False
for path in sys.argv[1:]:
    problems = check(path)
    for p in problems:
        print(f"{path}: {p}")
    failed |= bool(problems)
    if not problems:
        print(f"{path}: ok")
sys.exit(1 if failed else 0)
PY
