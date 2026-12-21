"""Writes assets/LICENSES.txt: every open-source library inside Backline with its own licence text, then the
fonts, music and photos (assets/CREDITS.txt and the fonts' OFL). Help > About > Licenses opens it.

Run from backline/ after changing dependencies:  python -I tools/licenses.py
Reads `cargo metadata` (offline) for the Windows and Mac builds, keeps the crates the app is built from (not the
build-only or test-only ones), and copies each crate's LICENSE / COPYING / NOTICE files from cargo's download folder.
The same text used by many crates is printed once, under the list of crates that use it.
"""

import json
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(HERE, "assets", "LICENSES.txt")
TARGETS = ["x86_64-pc-windows-msvc", "aarch64-apple-darwin"]
NAMES = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)", re.I)


def metadata(target):
    out = subprocess.run(
        ["cargo", "metadata", "--offline", "--format-version", "1", "--filter-platform", target],
        cwd=HERE, capture_output=True, text=True, encoding="utf-8", check=True,
    ).stdout
    return json.loads(out)


def shipped(meta):
    """The ids of the crates built into the app: the root's normal dependencies, all the way down."""
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = meta["resolve"]["root"]
    seen, todo = set(), [root]
    while todo:
        i = todo.pop()
        if i in seen:
            continue
        seen.add(i)
        for d in nodes[i]["deps"]:
            if any(k["kind"] is None for k in d["dep_kinds"]):
                todo.append(d["pkg"])
    seen.discard(root)
    return seen


def tidy(text):
    text = text.replace("\r\n", "\n").replace("\t", "    ")
    return "\n".join(l.rstrip() for l in text.strip("\n").split("\n"))


def licence_files(pkg):
    d = os.path.dirname(pkg["manifest_path"])
    files = []
    if pkg.get("license_file"):
        files.append(os.path.join(d, pkg["license_file"]))
    for f in sorted(os.listdir(d)):
        p = os.path.join(d, f)
        if os.path.isfile(p) and NAMES.match(f) and p not in files:
            files.append(p)
    fonts = os.path.join(d, "fonts")
    if os.path.isdir(fonts):
        files += [os.path.join(fonts, f) for f in sorted(os.listdir(fonts)) if f.endswith(".txt")]
    texts = []
    for p in files:
        try:
            with open(p, encoding="utf-8", errors="replace") as fh:
                t = tidy(fh.read())
            if t:
                texts.append(t)
        except OSError:
            pass
    return texts


STD = os.path.join(os.path.dirname(os.path.abspath(__file__)), "std")
# for a crate without a licence file: the first of these its licence names (Apache's text needs no names filled in)
PREFER = ["Apache-2.0", "MPL-2.0", "BSL-1.0", "MIT"]
# where the shared part of a licence starts: what's above it is the crate's own copyright notice
BODY = ["Permission is hereby granted", "Redistribution and use in source and binary forms",
        "This software is provided 'as-is'", "This Font Software is licensed"]


def std_text(spdx, pkg):
    with open(os.path.join(STD, spdx + ".txt"), encoding="utf-8") as fh:
        t = tidy(fh.read())
    if spdx == "MIT":
        names = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in pkg.get("authors") or []) or "the {} authors".format(pkg["name"])
        t = "Copyright (c) " + names + "\n\n" + t
    return t


def same(body):
    """Copies that differ only in spacing, punctuation or http/https count as one."""
    return re.sub(r"[^a-z0-9]", "", body.lower().replace("https", "http"))


def split(text):
    """(notice, body): the body is what many crates share word for word."""
    for b in BODY:
        i = text.find(b)
        if i >= 0:
            return text[:i].strip("\n"), text[i:]
    return "", text


def main():
    pkgs = {}
    for t in TARGETS:
        meta = metadata(t)
        by_id = {p["id"]: p for p in meta["packages"]}
        for i in shipped(meta):
            p = by_id[i]
            pkgs[(p["name"], p["version"])] = p
    rows = sorted(pkgs.values(), key=lambda p: (p["name"].lower(), p["version"]))

    groups = {}  # body (spaces evened out) -> [body, crates, notices]
    missing = []
    for p in rows:
        label = "{} {}".format(p["name"], p["version"])
        texts = licence_files(p)
        if not texts:
            missing.append(p)
            ids = re.findall(r"[A-Za-z0-9.\-]+", p.get("license") or "")
            pick = next((x for x in PREFER if x in ids), None)
            if pick:
                texts = [std_text(pick, p)]
                label += " (its package has no license file: the standard {} text)".format(pick)
        for t in texts:
            notice, body = split(t)
            g = groups.setdefault(same(body), [body, [], []])
            if label not in g[1]:
                g[1].append(label)
            if notice and notice not in g[2]:
                g[2].append(notice)

    w = []
    w.append("BACKLINE: CREDITS AND LICENSES")
    w.append("")
    w.append("Backline is built with these open-source libraries (Rust crates). Each one's license text follows the list,")
    w.append("printed once for all the crates that share it. The fonts, music and photos come after that.")
    w.append("")
    w.append("LIBRARIES ({})".format(len(rows)))
    w.append("")
    for p in rows:
        w.append("{} {}  ({})  {}".format(p["name"], p["version"], p.get("license") or "see below", p.get("repository") or ""))
    w.append("")
    w.append("LICENSE TEXTS")
    for body, users, notices in sorted(groups.values(), key=lambda g: (-len(g[1]), g[1][0])):
        w.append("")
        w.append("=" * 100)
        w.append("Used by: " + ", ".join(users))
        w.append("-" * 100)
        for n in notices:
            w.append(n)
        if notices:
            w.append("")
        w.append(body)
    w.append("")
    w.append("=" * 100)
    w.append("VISUALS (downloaded when first used, not inside Backline)")
    w.append("-" * 100)
    with open(os.path.join(HERE, "..", "retro", "LICENSE-wmp-legacy-visualizers.txt"), encoding="utf-8") as fh:
        w.append("The classic visualizers: wmp-legacy-visualizers by Ryan Circelli, run in Google's V8 (BSD license).")
        w.append("")
        w.append(tidy(fh.read()))
    w.append("")
    w.append("=" * 100)
    w.append("TOOLS DOWNLOADED WHEN FIRST USED (not inside Backline)")
    w.append("-" * 100)
    w.append("yt-dlp (The Unlicense), Deno (MIT), ONNX Runtime by Microsoft (MIT), and the HT-Demucs stem model by")
    w.append("Meta (MIT). Each comes with its own license from where it's downloaded.")
    w.append("")
    w.append("=" * 100)
    w.append("FONTS, MUSIC AND PHOTOS")
    w.append("-" * 100)
    with open(os.path.join(HERE, "assets", "CREDITS.txt"), encoding="utf-8") as fh:
        w.append(tidy(fh.read()))
    ofl = {}
    for f in sorted(os.listdir(os.path.join(HERE, "assets"))):
        if f.endswith("-OFL.txt"):
            with open(os.path.join(HERE, "assets", f), encoding="utf-8") as fh:
                t = tidy(fh.read())
            # the notice is each font's own; the licence below it is the same text for all
            cut = t.find("This Font Software is licensed")
            body = tidy(t[cut:]) if cut >= 0 else t
            ofl.setdefault(same(body), [body, []])[1].append((f[:-8], tidy(t[:cut]) if cut > 0 else ""))
    for body, fonts in ofl.values():
        w.append("")
        w.append("=" * 100)
        w.append("Fonts: " + ", ".join(n for n, _ in fonts))
        w.append("-" * 100)
        for _, notice in fonts:
            if notice:
                w.append(notice)
        w.append("")
        w.append(body)
    text = "\n".join(w) + "\n"
    with open(OUT, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(text)
    print("{} crates, {} license texts, {} without a file, {} KB".format(len(rows), len(groups), len(missing), len(text.encode()) // 1024))
    for p in missing:
        if not any(x in re.findall(r"[A-Za-z0-9.\-]+", p.get("license") or "") for x in PREFER):
            print("  NO TEXT:", p["name"], p["version"], p.get("license"))


if __name__ == "__main__":
    sys.exit(main())
