#!/usr/bin/env python3
"""Makes data/symbolics.json, the snapshot built into creed-lsp, from symbolics.dev's downloads.

    scripts/update-data.py                  # downloads the live release (65 MB)
    scripts/update-data.py symbolics.json   # or reads one already downloaded

It keeps what the server uses of each creed, confession, and catechism (not the commentaries):
names, chapters, and each paragraph's, question's, or clause's text, proofs, and relations.
"""
import json
import pathlib
import sys
import urllib.request

URL = "https://symbolics.dev/downloads/v1/symbolics.json"
OUT = pathlib.Path(__file__).resolve().parent.parent / "data" / "symbolics.json"


def unit(item, chapter=0):
    made = {"chapter": chapter, "number": item["number"]}
    if "question" in item:
        made["question"] = item["question"]
    made["text"] = item.get("answer", item.get("text"))
    if proofs := [p for s in item["segments"] for p in s["proofs"]]:
        made["proofs"] = proofs
    if item["relations"]:
        made["related"] = item["relations"]
    if item.get("section"):
        made["section"] = item["section"]
    return made


def work(doc):
    units = [unit(p, c["number"]) for c in doc["chapters"] for p in c["paragraphs"]]
    units += [unit(i) for i in doc["questions"] + doc["clauses"]]
    made = {k: doc[k] for k in ("id", "kind", "title", "short", "year", "edition", "modernized")}
    # The names are split at commas, some inside a name: leave out the pieces (`1742)`, `or a
    # Protestant Confession of Faith`)
    whole = lambda a: a.count("(") == a.count(")") and not a[0].islower()
    made["aliases"] = [a for a in doc["aliases"] if whole(a)]
    made["chapters"] = [{"number": c["number"], "title": c["title"]} for c in doc["chapters"]]
    made["sections"] = [{"number": s["number"], "title": s["title"]} for s in doc["sections"]]
    made["units"] = units
    made["text"] = None if units else doc["text"]
    return made


def main():
    if len(sys.argv) > 1:
        raw = pathlib.Path(sys.argv[1]).read_bytes()
    else:
        with urllib.request.urlopen(URL) as response:
            raw = response.read()
    docs = json.loads(raw)["documents"]
    versions = {d["version"] for d in docs}
    if len(versions) != 1:
        sys.exit(f"the documents are from several releases: {versions}")
    works = [work(d) for d in docs if d["kind"] in ("creed", "confession", "catechism")]
    data = {"version": versions.pop(), "works": works}
    OUT.write_text(json.dumps(data, ensure_ascii=False, separators=(",", ":")) + "\n")
    print(f"symbolics.dev {data['version']}: {len(works)} works, {OUT.stat().st_size / 1e6:.1f} MB")


main()
