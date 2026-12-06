#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
# Copyright (C) 2026 Abdiel Chávez
"""Genera assets/third-party.json: todo lo de terceros que viaja dentro del binario de Kinlo,
con su licencia y el texto que hay que distribuir junto con él.

Se corre a mano cada vez que cambia Cargo.lock (una prueba avisa si se olvida):

    python3 scripts/third-party.py

Qué entra:
- Los crates que se enlazan en Linux y en Windows (dependencias normales, sin macros
  procedurales ni dependencias de compilación, que no quedan en el binario).
- La biblioteca estándar de Rust, que también se enlaza dentro.
- El código C de libdbus, que el crate `dbus` compila adentro en Linux.
- Las fuentes embebidas en la interfaz.
"""

import hashlib
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "assets" / "third-party.json"
TARGETS = {
    "linux": "x86_64-unknown-linux-gnu",
    "windows": "x86_64-pc-windows-msvc",
}
LICENSE_FILE = re.compile(r"^(licen[cs]e|copying|copyright|notice|unlicense)", re.IGNORECASE)
# Slint se ofrece bajo tres licencias; Kinlo lo usa bajo la GPL-3.0-only.
ELECTED = {"slint": "GPL-3.0-only.txt"}


def run(*args: str) -> str:
    return subprocess.run(args, cwd=ROOT, check=True, capture_output=True, text=True).stdout


def shipped(target: str) -> set[str]:
    out = run(
        "cargo", "tree", "--locked", "--target", target,
        "-e", "normal,no-proc-macro", "--prefix", "none", "-f", "{p}",
    )
    return {line.split(" (")[0].strip() for line in out.splitlines() if line.strip()}


def lock_without_own_version() -> str:
    """Cargo.lock sin la versión de Kinlo: subir de versión no cambia a los terceros.

    La prueba `listing_matches_the_lock_file` hace lo mismo, así `up-version.sh`
    no obliga a regenerar el listado.
    """
    text = (ROOT / "Cargo.lock").read_bytes().decode("utf-8")
    return re.sub(r'(name = "kinlo"\nversion = ")[^"]*', r"\g<1>", text, count=1)


def read(path: pathlib.Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()


def license_files(package: dict) -> list[pathlib.Path]:
    folder = pathlib.Path(package["manifest_path"]).parent
    elected = next((f for prefix, f in ELECTED.items()
                    if package["name"] == prefix or package["name"].startswith("i-slint-")), None)
    if elected:
        return [folder / "LICENSES" / elected] if (folder / "LICENSES" / elected).exists() else []
    files = [p for p in folder.iterdir() if p.is_file() and LICENSE_FILE.match(p.name)]
    if package.get("license_file"):
        files.append(folder / package["license_file"])
    licenses_dir = folder / "LICENSES"
    if licenses_dir.is_dir():
        files += [p for p in licenses_dir.iterdir() if p.is_file()]
    return sorted({p.resolve() for p in files if p.exists()})


def with_holder(text: str, holder: str) -> str:
    """Cambia el renglón de plantilla «Copyright (c) <year> <copyright holders>» por el autor."""
    if not holder:
        return text
    return re.sub(r"^Copyright \(c\) <year>,? <copyright holders>$", f"Copyright (c) {holder}",
                  text, flags=re.MULTILINE)


class Texts:
    def __init__(self) -> None:
        self.items: list[str] = []
        self.index: dict[str, int] = {}

    def add(self, text: str) -> int:
        if text not in self.index:
            self.index[text] = len(self.items)
            self.items.append(text)
        return self.index[text]


def standard_text(spdx: str, authors: str, sysroot: pathlib.Path) -> str | None:
    """Texto estándar para un crate que no trae su archivo de licencia."""
    licenses = sysroot / "share" / "doc" / "rust" / "licenses"
    if "MIT" in spdx and (licenses / "MIT.txt").exists():
        lines = read(licenses / "MIT.txt").splitlines()
        # Quita el renglón de plantilla («<year> <copyright holders>»): va el del autor.
        body = "\n".join(line for line in lines if "<copyright holders>" not in line).strip()
        return f"Copyright (c) {authors}\n\n{body}" if authors else body
    if "Apache-2.0" in spdx and (licenses / "Apache-2.0.txt").exists():
        return read(licenses / "Apache-2.0.txt")
    return None


def main() -> int:
    meta = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1"))
    sysroot = pathlib.Path(run("rustc", "--print", "sysroot").strip())
    per_target = {os: shipped(triple) for os, triple in TARGETS.items()}
    texts = Texts()
    components = []
    missing = []

    for package in sorted(meta["packages"], key=lambda p: (p["name"], p["version"])):
        key = f'{package["name"]} v{package["version"]}'
        platforms = [os for os, names in per_target.items() if key in names]
        if not platforms or package["name"] == "kinlo":
            continue
        authors = ", ".join(re.sub(r"\s*<[^>]*>", "", a) for a in package.get("authors", []))
        files = license_files(package)
        indexes = [texts.add(with_holder(read(f), authors)) for f in files]
        if not indexes:
            fallback = standard_text(package.get("license") or "", authors, sysroot)
            if fallback is not None:
                indexes.append(texts.add(fallback))
        components.append({
            "name": package["name"],
            "version": package["version"],
            "license": package.get("license") or "",
            "kind": "crate",
            "platforms": platforms,
            "authors": authors,
            "url": package.get("repository") or package.get("homepage") or "",
            "texts": indexes,
        })

    # Sin archivo propio: se usa el texto de otro crate con exactamente la misma licencia.
    for component in components:
        if component["texts"]:
            continue
        donor = next((c for c in components if c["texts"] and len(c["texts"]) == 1
                      and c["license"] == component["license"]), None)
        if donor:
            component["texts"] = list(donor["texts"])
        else:
            missing.append(f'{component["name"]} v{component["version"]}')

    # La biblioteca estándar de Rust queda enlazada dentro del binario.
    licenses = sysroot / "share" / "doc" / "rust" / "licenses"
    components.append({
        "name": "Rust std",
        "version": run("rustc", "--version").split()[1],
        "license": "MIT OR Apache-2.0",
        "kind": "runtime",
        "platforms": list(TARGETS),
        "authors": "The Rust Project Developers",
        "url": "https://github.com/rust-lang/rust",
        "texts": [
            texts.add(with_holder(read(licenses / "MIT.txt"), "The Rust Project Developers")),
            texts.add(read(licenses / "Apache-2.0.txt")),
        ],
    })

    # `dbus` con `vendored` compila libdbus adentro: su licencia no es la del crate.
    dbus = next((p for p in meta["packages"] if p["name"] == "libdbus-sys"), None)
    if dbus:
        copying = pathlib.Path(dbus["manifest_path"]).parent / "vendor" / "dbus" / "COPYING"
        if not copying.exists():
            print(f"falta {copying}", file=sys.stderr)
            return 1
        components.append({
            "name": "libdbus",
            "version": "",
            "license": "AFL-2.1 OR GPL-2.0-or-later",
            "kind": "c-library",
            "platforms": ["linux"],
            "authors": "freedesktop.org",
            "url": "https://gitlab.freedesktop.org/dbus/dbus",
            "texts": [texts.add(read(copying))],
        })

    fonts = ROOT / "ui" / "fonts"
    for name, file, url in [
        ("Geist", "OFL-Geist.txt", "https://github.com/vercel/geist-font"),
        ("Geist Mono", "OFL-Geist.txt", "https://github.com/vercel/geist-font"),
        ("Instrument Serif", "OFL-InstrumentSerif.txt", "https://github.com/Instrument/instrument-serif"),
    ]:
        text = read(fonts / file)
        components.append({
            "name": name,
            "version": "",
            "license": "OFL-1.1",
            "kind": "font",
            "platforms": list(TARGETS),
            "authors": re.sub(r"^Copyright\s+(\(c\)\s*)?\d{4}(-\d{4})?\s*", "", text.splitlines()[0]).split(" (")[0],
            "url": url,
            "texts": [texts.add(text)],
        })

    if missing:
        print("Sin texto de licencia (agrega uno a mano):", *missing, sep="\n  ", file=sys.stderr)
        return 1

    components.sort(key=lambda c: c["name"].lower())
    lock = hashlib.sha256(lock_without_own_version().encode("utf-8")).hexdigest()
    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text(
        json.dumps({"lock_sha256": lock, "components": components, "texts": texts.items},
                   ensure_ascii=False, separators=(",", ":")) + "\n",
        encoding="utf-8",
    )
    print(f"{len(components)} componentes y {len(texts.items)} textos en {OUT.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
