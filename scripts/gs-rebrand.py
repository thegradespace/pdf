#!/usr/bin/env python3
"""Turn upstream's product names into ours in the strings people see.

  python3 scripts/gs-rebrand.py            rewrite the Rust sources in place (safe to run again)
  python3 scripts/gs-rebrand.py --check    list what is left; exit 1 if anything is

Run it again after every merge of an upstream release: new upstream strings arrive carrying
upstream's names. Only string literals are touched. Left alone on purpose:

- comments, and identifiers such as crate names (they are not shown to anyone);
- translation keys, the literal inside tl!(...) and friends: the English text is the key the
  translations are looked up by, so it must stay as upstream wrote it. Those strings are renamed
  when they are shown instead (crates/ui-egui/src/brand.rs, called from i18n), and a key this
  script did rename is looked up under upstream's spelling (`brand::upstream_key`);
- byte strings (b"..."): they are PDF names and markers written into files, part of the format;
- sample text in the tests of crates that show nothing to people (SKIP_CRATES below);
- names joined to other letters, such as the marked-content tag "PdfCraftImageCrop", which is
  part of what this program writes into PDF files and must still be recognised;
- a line marked `brand-ok:` with its reason, and the statement of origin and copyright notices,
  which upstream's licence requires to stay as they are.
"""
import pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
RENAMES = [
    (re.compile(r"\bPdfCraft Nightly\b"), "Gradespace PDF Nightly"),
    (re.compile(r"\bArtCraft Launcher\b"), "Gradespace Suite"),
    (re.compile(r"\b(?:PdfCraft|PDFCraft)\b"), "Gradespace PDF"),
    (re.compile(r"\bArtCraft\b"), "Gradespace"),
]
UPSTREAM = re.compile(r"\b(PdfCraft|PDFCraft|ArtCraft)\b")
# One token at a time over the whole file, so that a string running over several lines is one string:
# a comment, a character, a raw string, or a string.
TOKEN = re.compile(r"""//[^\n]*|/\*.*?\*/|'(?:[^'\\\n]|\\.)'|r(#*)"(?:.*?)"\1|"(?:[^"\\]|\\.)*["]""", re.S)
# What precedes a literal when it is a translation key.
I18N_CALL = re.compile(
    r"(?:\btl!|\btl_ctx!|\bi18n::t|\bi18n::tr|\bi18n::tr_ctx|\bi18n::tr_id|\bi18n::trn|\bi18n::has|\bt|\btr|\btr_ctx|\btr_id|\btrn|\bnotify_tr|\bmenu_label|\bcommand_label|\baction_label)"
    r"\s*\(\s*(?:[A-Za-z_:.()]+\s*,\s*)?(?:\"(?:[^\"\\\n]|\\.)*\"\s*,\s*)?$"
)
KEEP = ("based on PdfCraft by the ArtCraft team", "Copyright (c)", "Copyright ©")
SKIP_FILES = {
    "crates/ui-egui/src/brand.rs",
    # Tests whose sample text names upstream: a text box whose width the expected content stream
    # depends on, a Hebrew sentence to reorder, certificate and document-property samples, and the
    # "q %PdfCraft" wrapper this program writes into page content (a byte-string constant).
    "crates/annot/src/tests.rs",
    "crates/edit/src/bidi.rs",
    "crates/edit/src/tests.rs",
    "crates/engine/tests/it/marked_content_isolation.rs",
    "crates/organize/src/tests.rs",
    "crates/preflight/src/icc_legacy_test.rs",
    "crates/sign/tests/it/pdf.rs",
    "apps/pdfcraft-cli/tests/it/render.rs",
    "apps/pdfcraft-cli/tests/it/stdout.rs",
    "crates/ui-egui/tests/it/legacy_settings.rs",
}
# Crates whose tests use the name as sample text (a sentence to lay out or to find in a page), or
# that show nothing to people under the product's name.
SKIP_CRATES = ("crates/testkit/", "crates/oracle/", "crates/fonts/", "crates/geom/", "crates/cos/", "crates/filters/")


def process(path, check):
    text = path.read_text(encoding="utf-8")
    if not UPSTREAM.search(text):
        return []
    left = []

    def swap(m):
        lit = m.group(0)
        if lit.startswith(("//", "/*", "'")) or not UPSTREAM.search(lit) or any(k in lit for k in KEEP):
            return lit
        # Byte strings (b"..", br#".."#) are written into files: part of the format.
        if m.start() > 0 and text[m.start() - 1] in "bB" and (m.start() < 2 or not (text[m.start() - 2].isalnum() or text[m.start() - 2] == "_")):
            return lit
        line_start = text.rfind("\n", 0, m.start()) + 1
        line_end = text.find("\n", m.start())
        if "brand-ok:" in text[line_start : line_end if line_end >= 0 else len(text)]:
            return lit
        if I18N_CALL.search(text[max(0, m.start() - 200) : m.start()]):
            return lit
        new = lit
        for pattern, ours in RENAMES:
            new = pattern.sub(ours, new)
        if new != lit:
            left.append((text.count("\n", 0, m.start()) + 1, lit))
        return new

    new_text = TOKEN.sub(swap, text)
    if new_text != text and not check:
        path.write_text(new_text, encoding="utf-8")
    return left


def main():
    check = "--check" in sys.argv
    total = 0
    for top in ("crates", "apps"):
        for path in sorted((ROOT / top).rglob("*.rs")):
            rel = path.relative_to(ROOT).as_posix()
            if rel in SKIP_FILES or "/target/" in rel or rel.startswith(SKIP_CRATES):
                continue
            for number, lit in process(path, check):
                total += 1
                if check:
                    print(f"{rel}:{number}: {' '.join(lit.split())[:140]}")
    print(f"{'left to rename' if check else 'renamed'}: {total} string(s)")
    return 1 if check and total else 0


sys.exit(main())
