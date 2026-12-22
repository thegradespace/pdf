# Gradespace PDF

A PDF app for your own computer: read, comment on, fill in and sign PDFs; edit their text and
pictures; combine, split and reorder pages; recognise text in scans; and export to Word. It runs as
a desktop app on macOS, Windows and Linux, and has a command-line tool, `pdfcraft-cli`.

Gradespace PDF is based on PdfCraft by the ArtCraft team. The viewer, the editor, the file
handling and almost all of the code are theirs: see
[storytold/pdfcraft](https://github.com/storytold/pdfcraft). This fork is maintained by
Gradespace Ltd and is not affiliated with or endorsed by the ArtCraft team.

## What this fork changes

- **Gradespace names and look.** Our name, icon and the Gradespace colours in the light and dark
  themes. Files it saves name Gradespace PDF as their producer.
- **No upstream services.** It never asks upstream's servers for updates (new versions come from
  Gradespace), and it offers no links to upstream's website or chat.
- **Your settings carry over.** On first start it copies the settings, digital IDs and unsaved work
  of an earlier PdfCraft installation, and leaves that installation's own folder as it was.

## Status

Early. Version 0.23.100 follows upstream's stable release 0.23.2 (our patch number is upstream's plus 100, so our tags never clash with theirs). Builds are not yet signed for
distribution: a build made with `scripts/gs-mac-app.sh` runs only on the Mac that built it. The
Windows installer and the Linux packages are built unsigned on GitHub, to check the packaging
(`.github/workflows/gs-installers.yml`).

Not rebranded yet, so do not use them: upstream's own Mac packaging and Nightly scripts
(`packaging/macos/`, `packaging/nightly-*`) and the DMG background. They still carry upstream's
names, ids and links.

## Build

Needs a current stable Rust toolchain.

```sh
cargo build --release -p pdfcraft -p pdfcraft-cli
scripts/gs-mac-app.sh            # assembles dist/Gradespace PDF.app on a Mac
```

Crate, binary and environment-variable names keep upstream's `pdfcraft` spelling so that
upstream releases merge cleanly.

## Following upstream

This fork follows upstream's stable releases. After merging one:

```sh
python3 scripts/gs-rebrand.py    # rename the product in any new strings
python3 scripts/gs-packaging.py  # our names and ids in the Windows and Linux packaging
scripts/gs-brand-check.sh        # fails if a name, logo or link of upstream's came back
```

Upstream's tests include some that depend on the fonts and language data installed on the
machine, so compare a failing test with an untouched checkout of the same upstream tag before
treating it as a regression.

## Licence

MIT or Apache-2.0, at your choice, the same as upstream: see [LICENSE-MIT](LICENSE-MIT),
[LICENSE-APACHE](LICENSE-APACHE), [NOTICE](NOTICE) and [ATTRIBUTION.md](ATTRIBUTION.md).

Copyright (c) 2026 ArtCraft Team and the PdfCraft contributors. Gradespace changes copyright
(c) 2026 Gradespace Ltd.

The names "PdfCraft" and "ArtCraft" and their logos belong to the ArtCraft team and are used
here only to state where this software comes from (see
[docs/brand/LICENSE-brand.txt](docs/brand/LICENSE-brand.txt)). "Gradespace" is a name of
Gradespace Ltd.
