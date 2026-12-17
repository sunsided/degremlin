#!/usr/bin/env bash
# Seeds the fuzz corpora with the queries of the vendored upstream features.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
export PROJECT_ROOT

python3 - <<'PY'
import hashlib
import os
import pathlib

root = pathlib.Path(os.environ["PROJECT_ROOT"])
targets = ["fuzz_parse_cst", "fuzz_parse_ast", "fuzz_parse_hir", "fuzz_parse_roundtrip"]
queries = set()
for feature in (root / "tests/upstream/features").rglob("*.feature"):
    lines = feature.read_text().splitlines()
    for i, line in enumerate(lines):
        if line.strip().endswith(("the traversal of", "the graph initializer of")) and i + 1 < len(lines) and lines[i + 1].strip() == '"""':
            body = []
            for l in lines[i + 2:]:
                if l.strip() == '"""':
                    break
                body.append(l)
            queries.add("\n".join(body))

for target in targets:
    corpus = root / "fuzz/corpus" / target
    corpus.mkdir(parents=True, exist_ok=True)
    for query in queries:
        name = "seed-" + hashlib.sha1(query.encode()).hexdigest()[:16]
        (corpus / name).write_text(query)

print(f"seeded {len(queries)} queries into {len(targets)} corpora")
PY
