"""Writes the licence notices shipped in the downloads to target/notices/.

Needs cargo-about, at the version pinned in .github/workflows/release.yml.
"""

import json
import re
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "target" / "notices"
NOTICE_FILE = re.compile(r"(licen[cs]e|copying|copyright|notice|third.?party)", re.I)


def cargo_about(*args: str) -> None:
    command = ["cargo", "about", "generate", "--locked", "--fail", "--workspace"]
    subprocess.run([*command, *args], cwd=ROOT, check=True)


def squash(text: str) -> str:
    """The text without its layout, to compare two copies of a licence."""
    return " ".join(text.split())


def shipped_files(manifest: Path) -> list[Path]:
    """The licence and notice files at the root of a crate, or under LICENSES/."""
    crate = manifest.parent
    found = [*crate.glob("*"), *crate.glob("LICENSES/*")]
    return sorted(
        f
        for f in found
        if f.is_file()
        and NOTICE_FILE.search(f.name)
        and f.suffix not in (".rs", ".py")
        # Slint is used under the GPL, not under its other licences.
        and not f.name.startswith("LicenseRef-Slint")
    )


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    notices = OUT / "THIRD-PARTY-NOTICES.txt"
    listing = OUT / "crates.json"
    cargo_about("--output-file", str(notices), "about.hbs")
    cargo_about("--format", "json", "--output-file", str(listing))

    # cargo-about falls back to a generic text, without the copyright line, when
    # it does not recognise a crate's own file, and it ignores NOTICE files.
    crates = json.loads(listing.read_text(encoding="utf-8"))["crates"]
    printed = squash(notices.read_text(encoding="utf-8"))
    missing: dict[str, tuple[str, list[str]]] = {}
    for package in (entry["package"] for entry in crates):
        manifest = Path(package["manifest_path"])
        if manifest.is_relative_to(ROOT):
            continue
        for file in shipped_files(manifest):
            text = file.read_text(encoding="utf-8", errors="replace")
            key = squash(text)
            if key not in printed:
                name = file.relative_to(manifest.parent).as_posix()
                header = f"{package['name']} {package['version']}: {name}"
                missing.setdefault(key, (text, []))[1].append(header)
    with notices.open("a", encoding="utf-8") as out:
        out.write(f"\n{'=' * 80}\nOther files shipped by the crates\n{'=' * 80}\n")
        for text, headers in missing.values():
            out.write("\n" + "".join(f"--- {h}\n" for h in headers) + f"\n{text}")
    listing.unlink()

    sysroot = subprocess.check_output(["rustc", "--print", "sysroot"], text=True)
    shutil.copy(
        Path(sysroot.strip()) / "share/doc/rust/COPYRIGHT-library.html",
        OUT / "RUST-STANDARD-LIBRARY.html",
    )


if __name__ == "__main__":
    main()
