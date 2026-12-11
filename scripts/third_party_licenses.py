#!/usr/bin/env python3
"""Writes THIRD_PARTY_LICENSES.md: the licenses of what ships in the fairyflow wheel.

Rust: the normal (non-dev, non-build) dependencies of fairyflow-pyext, from `cargo metadata`.
npm: the production dependencies in web/package-lock.json, read from web/node_modules
(run `npm ci` in web/ first). The lists can include a package the bundle does not use.

To keep the file small, a package under "A OR B" is listed under the simplest license it offers
(it only has to comply with one), and each license text is printed once, followed by the
copyright lines of the packages using it. NOTICE files are kept per package.

    python3 scripts/third_party_licenses.py          # write the file
    python3 scripts/third_party_licenses.py --check  # fail if the file is out of date
"""

import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "THIRD_PARTY_LICENSES.md"
NAMES = ("licen", "copying", "unlicense", "notice", "copyright")


def license_files(directory: Path) -> list[Path]:
    if not directory.is_dir():
        return []
    found = [
        p
        for p in sorted(directory.iterdir())
        if p.is_file() and p.name.lower().startswith(NAMES) and p.suffix.lower() not in (".rs", ".js", ".json")
    ]
    return found


def rust_packages() -> list[dict]:
    meta = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--format-version", "1", "--locked"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout
    )
    by_id = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    root = next(p["id"] for p in meta["packages"] if p["name"] == "fairyflow-pyext")
    seen, stack = set(), [root]
    while stack:
        current = stack.pop()
        if current in seen:
            continue
        seen.add(current)
        for dep in nodes[current]["deps"]:
            if any(k["kind"] is None for k in dep["dep_kinds"]):
                stack.append(dep["pkg"])
    workspace = set(meta["workspace_members"])
    out = []
    for pid in sorted(seen - workspace, key=lambda i: (by_id[i]["name"], by_id[i]["version"])):
        p = by_id[pid]
        directory = Path(p["manifest_path"]).parent
        out.append({
            "name": p["name"], "version": p["version"], "license": p["license"] or "UNKNOWN",
            "files": license_files(directory),
        })
    return out


def npm_packages() -> list[dict]:
    web = ROOT / "web"
    lock = json.loads((web / "package-lock.json").read_text(encoding="utf-8"))
    out = []
    for path, info in sorted(lock["packages"].items()):
        if not path or info.get("dev") or info.get("link"):
            continue
        directory = web / path
        manifest = directory / "package.json"
        if not manifest.exists():
            sys.exit(f"{path} is not installed: run `npm ci` in web/")
        data = json.loads(manifest.read_text(encoding="utf-8"))
        lic = data.get("license") or info.get("license") or "UNKNOWN"
        if isinstance(lic, dict):
            lic = lic.get("type", "UNKNOWN")
        out.append({
            "name": data["name"], "version": data["version"], "license": lic,
            "files": license_files(directory),
        })
    return out


PREFERENCE = ["MIT", "0BSD", "ISC", "BSD-2-Clause", "BSD-3-Clause", "Zlib", "Unlicense", "CC0-1.0"]
KEYWORDS = {
    "MIT": "mit", "0BSD": "bsd", "ISC": "isc", "BSD-2-Clause": "bsd", "BSD-3-Clause": "bsd",
    "Zlib": "zlib", "Unlicense": "unlicense", "CC0-1.0": "cc0", "Apache-2.0": "apache",
    "Unicode-3.0": "unicode",
}
COPYRIGHT = re.compile(r"^\s*(copyright\s*(\(c\)|©|\d)|\(c\)\s*\d|©)", re.IGNORECASE)


def rank(license_id: str) -> int:
    base = license_id.split(" WITH ")[0]
    return PREFERENCE.index(base) if base in PREFERENCE else len(PREFERENCE) + (base != "Apache-2.0")


def chosen(expression: str) -> list[str]:
    """The licenses a package has to be used under: the simplest side of each OR."""
    tokens = re.findall(r"\(|\)|[^\s()]+", expression.replace("/", " OR "))
    at = 0

    def or_expr() -> list[str]:
        nonlocal at
        options = [and_expr()]
        while at < len(tokens) and tokens[at] == "OR":
            at += 1
            options.append(and_expr())
        return min(options, key=lambda o: max(map(rank, o)))

    def and_expr() -> list[str]:
        nonlocal at
        result = atom()
        while at < len(tokens) and tokens[at] == "AND":
            at += 1
            result += atom()
        return result

    def atom() -> list[str]:
        nonlocal at
        token = tokens[at]
        at += 1
        if token == "(":
            inner = or_expr()
            at += 1  # the closing bracket
            return inner
        if at + 1 < len(tokens) and tokens[at] == "WITH":
            token += f" WITH {tokens[at + 1]}"
            at += 2
        return [token]

    try:
        return or_expr()
    except IndexError:
        return [expression]


def applicable(files: list[Path], licenses: list[str]) -> list[Path]:
    """The license files of `licenses`; all of them when none can be told apart by name."""
    texts = [f for f in files if not f.name.lower().startswith("notice")]
    words = {KEYWORDS[l.split(" WITH ")[0]] for l in licenses if l.split(" WITH ")[0] in KEYWORDS}
    matching = [f for f in texts if any(w in f.name.lower() for w in words)]
    return matching or texts


def split_text(text: str) -> tuple[str, list[str]]:
    """A license text without its copyright lines, and those lines."""
    body, notices = [], []
    for line in text.splitlines():
        (notices if COPYRIGHT.match(line) else body).append(line)
    return "\n".join(body).strip(), [n.strip() for n in notices]


def heading(body: str) -> str:
    known = [
        ("Apache License", "Apache License 2.0"),
        ("SIL OPEN FONT LICENSE", "SIL Open Font License 1.1"),
        ("Unicode", "Unicode license"),
        ("Permission is hereby granted, free of charge", "MIT license"),
        ("Redistribution and use in source and binary forms", "BSD license"),
        ("Permission to use, copy, modify, and/or distribute", "ISC license"),
        ("provided 'as-is'", "Zlib license"),
        ("CC0", "CC0 1.0"),
    ]
    for phrase, name in known:
        if phrase.lower() in body.lower():
            return name
    return next((l.strip() for l in body.splitlines() if l.strip()), "License")[:60]


def render() -> str:
    lines = [
        "# Third-party licenses",
        "",
        "FairyFlow itself is licensed under MIT or Apache-2.0, at your option (see `LICENSE-MIT` and",
        "`LICENSE-APACHE`). The wheel also contains the software below, under its own licenses. This",
        "file is generated by `scripts/third_party_licenses.py`; do not edit it by hand.",
        "",
        "The web interface uses the fonts Inter and JetBrains Mono (SIL Open Font License 1.1), listed",
        "with the npm packages as `@fontsource/inter` and `@fontsource/jetbrains-mono`.",
        "The player embeds Inter Regular (SIL Open Font License 1.1, Copyright (c) 2016 The Inter",
        "Project Authors); its license text is in `crates/player/assets/OFL.txt`.",
        "Formulas are typeset with New Computer Modern Math Regular, which the wheel embeds (GUST",
        "Font License, Copyright (C) 2019-2026 Antonis Tsolomitis); its license text is in",
        "`crates/math/assets/GUST-FONT-LICENSE.txt`.",
        "",
    ]
    for title, packages in (("Rust crates", rust_packages()), ("npm packages", npm_packages())):
        lines += [f"## {title}", ""]
        texts: dict[str, str] = {}
        users: dict[str, list[str]] = {}
        names: dict[str, str] = {}
        notices: list[str] = []
        unlicensed = []
        for p in packages:
            used = chosen(p["license"])
            label = f"{p['name']} {p['version']} ({' AND '.join(used)})"
            files = applicable(p["files"], used)
            if not files:
                unlicensed.append(label)
            for f in files:
                body, copyrights = split_text(f.read_text(encoding="utf-8", errors="replace"))
                key = hashlib.sha256(" ".join(body.split()).encode()).hexdigest()
                texts.setdefault(key, body)
                names.setdefault(key, " AND ".join(used))
                entry = label + "".join(f"\n  - {c}" for c in dict.fromkeys(copyrights))
                if entry not in users.setdefault(key, []):
                    users[key].append(entry)
            for f in p["files"]:
                if f.name.lower().startswith("notice"):
                    notices.append(f"#### {p['name']} {p['version']}\n\n```text\n{f.read_text(encoding='utf-8', errors='replace').strip()}\n```")
        for key in sorted(texts, key=lambda k: (-len(users[k]), heading(texts[k]))):
            lines += [f"### {heading(texts[key])}", "", "Used by:", ""]
            lines += [f"- {u}" for u in users[key]]
            lines += ["", "```text", texts[key], "```", ""]
        if notices:
            lines += ["### Notices", "", *notices, ""]
        if unlicensed:
            lines += [
                "### Without a license file in the package",
                "",
                "These packages declare their license in their metadata (given in brackets) but ship",
                "no license text, so the text of the named license applies.",
                "",
            ]
            lines += [f"- {u}" for u in unlicensed]
            lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def main() -> None:
    text = render()
    if "--check" in sys.argv:
        if not OUT.exists() or OUT.read_text(encoding="utf-8") != text:
            sys.exit("THIRD_PARTY_LICENSES.md is out of date: run scripts/third_party_licenses.py")
        return
    OUT.write_text(text, encoding="utf-8", newline="\n")
    print(f"wrote {OUT.relative_to(ROOT)} ({len(text) // 1024} KiB)")


if __name__ == "__main__":
    main()
