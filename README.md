<div align="center">
  <img src="assets/rustpdf.png" width="112" alt="RustPDF app icon">
  <h1>RustPDF</h1>
  <p><strong>Offline PDF Studio for Windows</strong></p>
  <p>30 PDF tools. One desktop app. Your files stay on your device.</p>

https://github.com/user-attachments/assets/fb9d69cc-bbb3-43fb-b887-76337a998782


  <img src="assets/readme-banner.gif" width="1000" alt="RustPDF: 30 tools, built with Rust, open to contributions. Decorative animation, not a performance demonstration.">
  <img src="assets/workflow-loop.gif" width="1000" alt="Animated overview of RustPDF's Organize, Split, and Compress PDF tools.">

  <p>
    <a href="https://github.com/badgujarkunal93-blip/rustpdf/releases/latest"><img src="https://img.shields.io/github/v/release/badgujarkunal93-blip/rustpdf?display_name=tag&style=for-the-badge&color=5845F5" alt="Latest release"></a>
    <a href="LICENSE"><img src="https://img.shields.io/github/license/badgujarkunal93-blip/rustpdf?style=for-the-badge&color=16AF69" alt="MIT License"></a>
    <img src="https://img.shields.io/badge/platform-Windows%20x64-009DCD?style=for-the-badge" alt="Windows x64">
    <img src="https://img.shields.io/badge/built%20with-Rust-F07032?style=for-the-badge&logo=rust" alt="Built with Rust">
  </p>

  <p>
    <a href="https://github.com/badgujarkunal93-blip/rustpdf/releases/latest"><strong>Download RustPDF</strong></a>
    ·
    <a href="#features">Explore features</a>
    ·
    <a href="#contributing">Contribute</a>
    ·
    <a href="#paid-promotion--sponsorship">Paid sponsorship</a>
  </p>
</div>

---

RustPDF is an open-source Windows desktop app for common PDF tasks. It combines 30 tools in one Rust application, with file operations performed locally by the app. Windows previews use the native `Windows.Data.Pdf` renderer.

The README animations are original RustPDF artwork. Their lightweight, self-contained presentation was inspired by [living-canvas](https://github.com/shouvik12/living-canvas) and [look-what-i-can-do](https://github.com/SuperLogicAI/look-what-i-can-do), both MIT-licensed projects.

## Download

Get the current Windows release from [GitHub Releases](https://github.com/badgujarkunal93-blip/rustpdf/releases/latest).

| v0.1.0 download | File size | Choose it if… |
|---|---:|---|
| [Windows installer](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.1.0/RustPDF-0.1.0-Setup-x64.exe) | 6.87 MB (6.55 MiB) | You want RustPDF installed in Windows. |
| [Portable ZIP](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.1.0/RustPDF-windows-x64-portable.zip) | 7.13 MB (6.80 MiB) | You want to extract the app and run it without an installer. |

Sizes are the exact GitHub Release asset sizes, rounded to two decimals. The installer is unsigned; Windows may show a publisher warning.

## Why RustPDF

- **Aiming for lightning-fast workflows.** Built with Rust, with background processing and lazy page previews. This is a design goal; startup and processing speeds have not been benchmarked.
- **One place for 30 PDF tools** covering page organization, conversion, security, and optimization.
- **Local file workflow:** open and process PDFs in the desktop app without sending them to a web service.
- **Native Windows previews** powered by `Windows.Data.Pdf`.
- **Built with Rust** using `eframe`/`egui` for the interface and `lopdf` for PDF operations.
- **Open source under MIT** so the community can inspect and contribute to the project.

### A practical comparison

| | RustPDF v0.1.0 | Browser-based PDF services |
|---|---|---|
| Where it runs | Windows desktop app | Web browser; provider workflow varies |
| Built-in PDF tools | 30 | Varies by service |
| File workflow | Files are opened and processed by the local app | File handling depends on the provider; some services upload files |
| Download | 6.87 MB installer or 7.13 MB portable ZIP | Usually no desktop installer |
| Speed comparison | Not benchmarked | Not benchmarked |

This is a workflow comparison, not a performance or feature ranking against a particular product. No controlled speed comparison has been published.

## Features

| 📚 Bring order | ✂️ Make it fit | 🎨 Make it yours | 🤝 Build together |
|---|---|---|---|
| Organize and merge pages | Split, crop, and compress | Watermarks and page numbers | MIT license and open contributions |

### Organize & split

- **View PDF** - Read-only viewer for the active PDF with a table-of-contents and thumbnail sidebar, zoom, fit to width/page, view-only rotation, continuous scrolling, and full screen. Shortcuts: `+`/`-` zoom, `0` fit width, `F` toggle fit width/page, `F11` full screen, `Home`/`End` first/last page.
- **Organize PDFs** — Preview page thumbnails, reorder pages, select multiple pages, rotate or delete, and undo/redo changes.
- **Merge PDF** — Combine files, reorder them, and enter page ranges for individual files.
- **Split PDF** — Split by page ranges, every page, fixed page counts, approximate file size, or bookmarks.
- **Extract PDF Pages** — Save selected page ranges to a new PDF.
- **Remove PDF Pages** — Remove selected ranges with a guard against saving an empty document.
- **Sort PDF Pages** — Reverse pages or sort odd and even pages.
- **Rotate PDF Pages** — Rotate all pages or selected pages.
- **Pages per Sheet** — Arrange two or four source pages on each sheet.

### Convert & create

- **Images to PDF** — Create PDFs from PNG, JPG, or WebP images with page-size and margin options.
- **Extract PDF Images** — Export embedded raster images.
- **PDF to Images** — Render pages as PNG or JPG with configurable DPI.
- **PDF to Text** — Export extracted text to `.txt` files.
- **Add Watermark** — Apply text or image watermarks with color, opacity, position, tiling, angle, and page-range options.
- **Add Page Numbers** — Choose from six positions and three formats, with start number, size, margin, and page-range controls.
- **PDF Overlay** — Place another PDF over a document’s pages.

### Security & sign

- **Sign PDF** — Place a signature image on a page.
- **Protect PDF** — Encrypt with AES-256 and configure print, copy, and edit permissions.
- **Unlock PDF** — Decrypt password-protected PDFs when you provide the password.
- **Redact PDF** — Mark content on the preview for removal.
- **Flatten PDF** — Remove interactive form and annotation behavior.
- **Remove Metadata** — Clear document info, XMP metadata, and `PieceInfo` entries.

### Optimize & advanced

- **Compress PDF** — Choose a compression level, adjust image quality and downsampling, and optionally set a target size.
- **Web Optimize PDF** — Compress streams for web viewing.
- **Crop PDF** — Trim page margins.
- **Repair PDF** — Rebuild and clean up damaged PDFs where possible.
- **Compare PDFs** — Compare page counts, file sizes, PDF versions, and content streams.
- **Edit Metadata** — Change title, author, subject, keywords, creator, and producer fields.
- **Edit Bookmarks** — Add or replace PDF outline bookmarks.
- **Change Page Size** — Scale pages to A4 or Letter.

### Batch tools

Batch mode is available for supported operations, including compression, rotation, unlocking, metadata removal, and watermarking.

## Build from Source

Building requires 64-bit Windows 10 or 11 (page previews use the native `Windows.Data.Pdf` API) and [rustup](https://rustup.rs). Both Windows toolchains are supported — pick one:

### Option A: MSVC (matches CI)

1. Install [Visual Studio 2022 Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload. This provides the linker and the Windows SDK, including `rc.exe` for embedding the app icon and version info.
2. Use the default stable toolchain:

   ```powershell
   rustup default stable-msvc
   ```

### Option B: MinGW-w64 (GNU)

1. Install the GNU toolchain:

   ```powershell
   rustup toolchain install stable-x86_64-pc-windows-gnu
   ```

2. Install MinGW-w64 so `gcc` and `windres.exe` are on `PATH`. With [MSYS2](https://www.msys2.org):

   ```powershell
   pacman -S mingw-w64-ucrt-x86_64-toolchain
   ```

   and add `C:\msys64\ucrt64\bin` to `PATH`. `build.rs` also looks for `windres.exe` at `C:\msys64\ucrt64\bin` automatically.

3. Build with the GNU toolchain (drop the `+` form if you set it as default via `rustup default stable-x86_64-pc-windows-gnu`):

   ```powershell
   cargo +stable-x86_64-pc-windows-gnu test --locked
   cargo +stable-x86_64-pc-windows-gnu build --release --locked
   ```

### Run and package

```powershell
cargo test --locked
cargo build --release --locked
```

The binary is written to `target\release\rustpdf.exe`. A portable copy only needs the `.exe`; to match the official portable ZIP, bundle `rustpdf.exe`, `assets/rustpdf.ico`, and `README.md`. The Windows installer is built with [Inno Setup](https://jrsoftware.org/isinfo.php) (`choco install innosetup`, then `iscc installer/rustpdf.iss`).

If neither `rc.exe` nor `windres.exe` is found, the build still succeeds but prints a warning and skips embedding the icon and version info.

## Contributing

RustPDF is open to open-source contributions. Bug reports, reproducible issues, documentation fixes, translations, and focused pull requests are welcome.

1. Fork the repository and create a branch for your change.
2. Keep pull requests focused and describe how you verified the change.
3. Run the test suite before opening the pull request:

   ```powershell
   cargo test --locked


## Paid promotion & sponsorship

Interested in a **paid advertisement, sponsored demo, or promotional collaboration**? [Open a paid-promotion inquiry](https://github.com/badgujarkunal93-blip/rustpdf/issues/new?title=Paid%20promotion%20inquiry) and include the proposed format, timing, and budget.

Please don’t post private payment details or personal information in a public issue. Arrange those details privately with the maintainer after initial contact.
