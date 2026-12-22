# RustPDF — Offline PDF Studio

An ultra-fast, **100% offline** desktop PDF studio built in pure Rust (`eframe`/`egui 0.31`, `lopdf 0.48`, `image 0.25`, `rayon 1.10`, `rfd 0.15`, and native `Windows.Data.Pdf` live previews).

- **Zero network calls, zero telemetry** — every file stays on your machine.
- **Non-blocking UI** — all PDF processing runs on background threads with atomic temp-file writes and cancel support.
- **Colorful desktop studio UI** with coordinated tool icons, Light/Dark mode, and lazy DPI-aware live scrollable previews.

---

## All 29 Offline Tools

### Organize & Split
- **Organize PDFs** — Thumbnails per row, drag-and-drop reorder, multi-select (`Ctrl`/`Shift` click), bulk rotate/delete, Undo/Redo (`Ctrl+Z`/`Ctrl+Y`).
- **Merge PDF** — Drag-and-drop reorder, per-file page ranges, live total page count.
- **Split PDF** — Page ranges, Burst all pages, Every N pages, By file size (KB), By bookmarks.
- **Extract PDF Pages** — Save selected page ranges to a new PDF.
- **Remove PDF Pages** — Defaults empty; blocks saving if 0 pages would remain.
- **Sort PDF Pages** — Reverse, odd-first, or even-first.
- **Rotate PDF Pages** — Bulk or selective rotation (**Batch mode supported**).
- **Pages per Sheet** — 2-up or 4-up N-up sheet layout.

### Convert & Create
- **Images to PDF** — Bundle PNG, JPG, WebP with page size presets & margins.
- **Extract PDF Images** — Export embedded raster images to a folder.
- **PDF to Images** — Render pages to PNG or JPG (72–300 DPI).
- **PDF to Text** — Extract readable text page-by-page to `.txt`.
- **Add Watermark** — Text or image watermark (alpha SMask), RGB color picker, position/tile grid, opacity, angle, page range (**Batch mode supported**).
- **Add Page Numbers** — 6 positions, 3 formats (`1`, `Page 1`, `1/N`), start number, font size, margin, page range.
- **PDF Overlay** — Stamp letterhead or background PDF across every page.

### Security & Sign
- **Sign PDF** — Place a signature image with alpha transparency onto any page.
- **Protect PDF** — **AES-256** (`EncryptionVersion::V5`), print/copy/edit permission checkboxes, show/hide toggle & confirm password field.
- **Unlock PDF** — Decrypt password-protected PDFs (**Batch mode supported**).
- **Redact PDF** — Drag boxes directly on the live preview; permanently strips matching text/image operators and paints solid black overlays.
- **Flatten PDF** — Strip interactive forms and annotations.
- **Remove Metadata** — Wipe `/Info`, XMP, and `PieceInfo` (**Batch mode supported**).

### Optimize & Advanced
- **Compress PDF** — Low/Medium/High presets, custom JPEG quality slider, max image dimension downsampling, optional target max KB, estimated size preview (**Batch mode supported**).
- **Web Optimize PDF** — Compress streams for fast viewing.
- **Crop PDF** — Trim page margins cleanly.
- **Repair PDF** — Rebuild and prune broken PDFs.
- **Compare PDFs** — Diff page counts, sizes, versions, and content streams.
- **Edit Metadata** — Update Title, Author, Subject, Keywords, Creator, Producer.
- **Edit Bookmarks** — Add or replace outline bookmarks.
- **Change Page Size** — Scale pages to A4 or Letter.

---

## Keyboard Shortcuts
| Shortcut | Action |
|---|---|
| `Ctrl + K` | Jump to tool search |
| `Ctrl + O` | Open a PDF file |
| `Ctrl + Z / Y` | Undo / Redo (Organize PDFs) |
| `Alt + Left / Right` | Back / Forward |
| `Esc` | Close dialog / Return Home |
| `?` | Toggle Keyboard Shortcuts cheat sheet |

---

## Building & Packaging

## Download for Windows

Download the latest installer (`RustPDF-<version>-Setup-x64.exe`) or portable ZIP from the [GitHub Releases](https://github.com/badgujarkunal93-blip/rustpdf/releases) page. The installer is signed only if a maintainer adds code-signing; Windows may show a publisher warning for unsigned builds. The portable ZIP needs no installation: extract it and run `rustpdf.exe`.

```powershell
# Run all tests
cargo test --locked

# Build optimized release binary
cargo build --release --locked
```

- **App icon:** `assets/rustpdf.ico` (and `assets/rustpdf.png`).
- **Windows installer:** Compile `installer/rustpdf.iss` with Inno Setup (includes optional Desktop shortcut & `.pdf` "Open with RustPDF" association). The release workflow supplies the version from the pushed `v*` tag.
- **CI & releases:** `.github/workflows/release.yml` runs `cargo test`, builds the Windows binary, and packages a portable ZIP. Pushing a `v*` tag also builds the Inno Setup installer and publishes both files as a GitHub Release.
- **Cross-platform preview note:** Windows uses native zero-bloat `Windows.Data.Pdf` GPU rendering. Non-Windows builds compile cleanly with preview stubs; optional `pdfium-render` can be added behind a Cargo feature flag if cross-platform rendering is needed later.

---

## Settings, Persistence & Logs
Stored locally in `%APPDATA%\RustPDF\` (zero network calls):
- `config.json` — Theme (Light/Dark), preview quality, overwrite prompt, window size, favorites, recent tools, recent files, first-run onboarding state.
- `rustpdf.log` — Optional local error log (toggle in Settings).
- `crash.log` — Panic hook crash details so unexpected crashes never vanish silently.

---

## Changelog
### v0.1.0 (Production Readiness Phases 1–4)
- **Phase 1:** Remove Pages empty default & 0-page guard, lazy DPI-aware preview caching, Organize thumbnails/drag-drop/multi-select/Undo-Redo, inline range validation, last-used folder memory + Open File button, encrypted PDF password prompt, fixed Home card descriptions & removed hardcoded `-70%` badge.
- **Phase 2:** Added PDF to Images, PDF to Text, Redact PDF (true content removal), AES-256 Protect with permissions & confirm field, advanced Page Numbers (6 positions / 3 formats), advanced Watermark (image / color / tiling / range), advanced Compress (quality / downsample / target KB / estimate), advanced Split (every N / by size / by bookmarks), Merge drag-reorder & per-file ranges, and parallel Batch Mode (`rayon`) for Compress, Rotate, Unlock, Remove Metadata, and Watermark.
- **Phase 3:** Added Settings page, Light/Dark theme, offline JSON config persistence, CLI "Open with RustPDF" & Recent Files strip, keyboard shortcuts + `?` cheat sheet, tooltips, friendly errors with Copy details & one-click Repair jump, local error log, and panic hook.
- **Phase 4:** Generated `assets/rustpdf.ico`, added About panel, Inno Setup installer script (`installer/rustpdf.iss`), GitHub Actions CI/release workflow (`.github/workflows/release.yml`), 500-page & Unicode stress tests, and updated documentation.
