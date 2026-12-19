#!/usr/bin/env python3
"""Give the Windows installer and the Linux packages Gradespace's names and ids.

Upstream's packaging names the product, its maker, its links, its Windows upgrade
identity and its app id. A fork must not ship under any of those: the Windows
upgrade code in particular would make our installer replace upstream's program.

Run again after merging an upstream release:

    python3 scripts/gs-packaging.py          # change files
    python3 scripts/gs-packaging.py --check  # only report what is left

It renames files that carry the app id, then rewrites text. The program files keep
their names (pdfcraft, pdfcraft-cli), as on the Mac. The Mac bundle
(packaging/macos/Info.plist.in, package.sh) is kept by hand.
"""

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

OLD_ID = "ai.storyteller.pdfcraft"
NEW_ID = "com.gradespace.pdf"
OLD_UPGRADE = "EA00C367-7270-4C50-9D8B-A7A5C88AD27F"
# Made once for Gradespace PDF. Never change it after a release: Windows uses it to find
# the copy to update. Not upstream's and not Gradespace Write's.
NEW_UPGRADE = "8553DF6A-B2CB-4F45-B3E8-F0990DF7D108"
SOURCE = "https://github.com/thegradespace/pdf"

# Applied to every tracked text file: the app id is one identity across code and packaging.
# Not the Nightly channel's id (ai.storyteller.pdfcraft.nightly): upstream's shared library derives
# it from the app's machine name for its launcher, and this fork ships no Nightly.
OLD_ID_RE = re.compile(r"ai\.storyteller\.pdfcraft(?!\.nightly|\\\.nightly)")
EVERYWHERE = [
    ('developer id="ai.storyteller"', 'developer id="com.gradespace"'),
]

# Applied only under packaging/windows and packaging/linux, in this order.
PACKAGING = [
    # Components: our own GUIDs, made once. The files they stand for live in our folder, not
    # upstream's, and Windows counts a component's users by GUID across every installed product,
    # so sharing upstream's would let one uninstall break the other. Never change them after a release.
    ("E724C1C6-091F-4E21-A685-80D089FDBE21", "F4B5D845-56D7-480E-886D-74A426AF4D4F"),
    ("DC028192-C233-4F99-9A77-ED458C60DF26", "039B55AB-DF0E-4ECF-9D2E-8EE6672D90DF"),
    ("F6948627-32AB-4D78-8865-0FDF417CE442", "AF578F53-505E-46C0-AF10-81699F1A4C7D"),
    ("439F084F-657D-4AC2-A4CC-F099C518D71F", "20A27B47-4E45-4902-A516-1AC4FE0683BA"),
    ("1B783BF3-12DF-4588-AF80-E2CEA8BC1E5A", "9E51A657-16B2-43DB-BBC0-C3AB11673E37"),
    # The installer test looks for the menu verb by its real name.
    ("'Gradespace PDF\\.CreatePdf'", "'GradespacePDF\\.CreatePdf'"),
    (OLD_UPGRADE, NEW_UPGRADE),
    ("Learning Machines LLC", "Gradespace Ltd"),
    ("https://getartcraft.com/apps/pdfcraft", SOURCE),
    ("https://discord.gg/artcraft", SOURCE + "/issues"),
    ("https://raw.githubusercontent.com/storytold/pdfcraft/", "https://raw.githubusercontent.com/thegradespace/pdf/"),
    ("https://github.com/storytold/pdfcraft", SOURCE),
    ("ghcr.io/storytold/pdfcraft", "ghcr.io/thegradespace/pdf"),
    ("storytold/pdfcraft", "thegradespace/pdf"),
    ("${GITHUB_ACTOR:-storytold}", "${GITHUB_ACTOR:-thegradespace}"),
    ("PdfCraft maintainers <pdfcraft@storyteller.ai>", "Gradespace PDF maintainers <support@thegradespace.com>"),
    ("<pdfcraft@storyteller.ai>", "<support@thegradespace.com>"),
    # The Flatpak may read the suite launcher's shared data folder; ours has no launcher yet, and
    # the folder is named after the suite.
    ("xdg-data/ArtCraft/versions", "xdg-data/Gradespace/versions"),
    ("ArtCraft Launcher", "Gradespace Suite"),
    ("PdfCraft Nightly", "Gradespace PDF Nightly"),
]
# File-type ids must be one word. The registry key is the product's name as written, spaces and
# all: upstream's installer check looks for "Software\<name>".
PACKAGING_RE = [
    (re.compile(r"(Software\\+)GradespacePDF\b(?!\.)"), r"\1Gradespace PDF"),
    (re.compile(r"\bPdfCraft\.(?=[A-Z])"), "GradespacePDF."),
    (re.compile(r"\bPdfCraft\b"), "Gradespace PDF"),
    (re.compile(r"\bArtCraft\b"), "Gradespace"),
    # "Gradespace" is longer than eight letters, so the installer stores the folder as
    # "short|long". Upstream's check compared the whole field, which only worked for "ArtCraft".
    (re.compile(r"(\$\w+\['CraftSuiteFolder'\]\[1\]) -ne 'Gradespace'"), r"(\1 -split '\\|')[-1] -ne 'Gradespace'"),
]

PACKAGING_DIRS = ("packaging/windows/", "packaging/linux/")
# storytold/craft-* are upstream's own libraries, which we still fetch from them.
# The portable data folder PdfCraftData keeps its name (an existing portable copy's data is there),
# and the Nightly id is upstream's library's.
LEFT = re.compile(r"PdfCraft(?!Data)|ArtCraft|artcraft|storytold(?!/craft-)|Learning Machines|ai\.storyteller(?!\.pdfcraft\.nightly)|storyteller\.ai|" + OLD_UPGRADE)


def tracked() -> list[str]:
    out = subprocess.run(["git", "ls-files"], cwd=ROOT, check=True, capture_output=True, text=True).stdout
    return [line for line in out.splitlines() if line]


def rename_files(check: bool) -> int:
    count = 0
    for name in tracked():
        if OLD_ID not in name:
            continue
        count += 1
        if not check:
            subprocess.run(["git", "mv", name, name.replace(OLD_ID, NEW_ID)], cwd=ROOT, check=True)
    return count


def rewrite(name: str, text: str) -> str:
    text = OLD_ID_RE.sub(NEW_ID, text)
    for old, new in EVERYWHERE:
        text = text.replace(old, new)
    if name.startswith(PACKAGING_DIRS):
        for old, new in PACKAGING:
            text = text.replace(old, new)
        for pattern, new in PACKAGING_RE:
            text = pattern.sub(new, text)
    return text


def main() -> int:
    check = "--check" in sys.argv
    renamed = rename_files(check)
    changed = 0
    left: list[str] = []
    me = "scripts/gs-packaging.py"
    for name in tracked():
        path = ROOT / name
        if name == me or not path.is_file():
            continue
        try:
            raw = path.read_bytes()
            text = raw.decode("utf-8")
        except (UnicodeDecodeError, OSError):
            continue
        new = rewrite(name, text)
        if new != text:
            changed += 1
            if not check:
                # Keep the file's own line endings (some Windows scripts use CRLF).
                path.write_bytes(new.encode("utf-8"))
        if name.startswith(PACKAGING_DIRS):
            for number, line in enumerate(new.splitlines(), 1):
                if LEFT.search(line):
                    left.append(f"{name}:{number}: {line.strip()[:140]}")
    verb = "would change" if check else "changed"
    print(f"{verb}: {changed} file(s); files to rename: {renamed}; upstream names left in Windows and Linux packaging: {len(left)}")
    for line in left:
        print("  " + line)
    return 1 if (check and (changed or renamed)) else 0


if __name__ == "__main__":
    sys.exit(main())
