<div align="center">
  <img src="assets/rustpdf.png" width="112" alt="RustPDF app icon">
  <h1>RustPDF</h1>
  <p><strong>Offline PDF Studio for Windows</strong></p>
  <p>29 PDF tools. One desktop app. Your files stay on your device.</p>
  <img src="assets/readme-banner.gif" width="1000" alt="RustPDF: 29 tools, built with Rust, open to contributions. Decorative animation, not a performance demonstration.">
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
  </p>
</div>

---

RustPDF is an open-source Windows desktop app for common PDF tasks. It combines 29 tools in one Rust application, with file operations performed locally by the app. Windows previews use the native `Windows.Data.Pdf` renderer.

## Launch film

https://github.com/badgujarkunal93-blip/rustpdf/raw/refs/heads/main/assets/rustpdf-launch-film-16x9.mp4

45-second, 1080p launch film (H.264 video, AAC audio).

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
- **One place for 29 PDF tools** covering page organization, conversion, security, and optimization.
- **Local file workflow:** open and process PDFs in the desktop app without sending them to a web service.
- **Native Windows previews** powered by `Windows.Data.Pdf`.
- **Built with Rust** using `eframe`/`egui` for the interface and `lopdf` for PDF operations.
- **Open source under MIT** so the community can inspect and contribute to the project.

### A practical comparison

| | RustPDF v0.1.0 | Browser-based PDF services |
|---|---|---|
| Where it runs | Windows desktop app | Web browser; provider workflow varies |
| Built-in PDF tools | 29 | Varies by service |
| File workflow | Files are opened and processed by the local app | File handling depends on the provider; some services upload files |
| Download | 6.87 MB installer or 7.13 MB portable ZIP | Usually no desktop installer |
| Speed comparison | Not benchmarked | Not benchmarked |

This is a workflow comparison, not a performance or feature ranking against a particular product. No controlled speed comparison has been published.

## Features

| 📚 Bring order | ✂️ Make it fit | 🎨 Make it yours | 🤝 Build together |
|---|---|---|---|
| Organize and merge pages | Split, crop, and compress | Watermarks and page numbers | MIT license and open contributions |

### Organize & split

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

## Contributing

RustPDF is open to open-source contributions. Bug reports, reproducible issues, documentation fixes, translations, and focused pull requests are welcome.

1. Fork the repository and create a branch for your change.
2. Keep pull requests focused and describe how you verified the change.
3. Run the test suite before opening the pull request:

   ```powershell
   cargo test --locked
   ```

Please open an issue first for larger changes so the approach can be discussed.

## Paid promotion & sponsorship

Interested in a paid advertisement, sponsored demo, or other promotional collaboration? [Open a paid-promotion inquiry](https://github.com/badgujarkunal93-blip/rustpdf/issues/new?title=Paid%20promotion%20inquiry) and include the proposed format, timing, and budget. Please don’t post private payment or personal information in a public issue; arrange those details privately with the maintainer after initial contact.

## Build from source

Requirements: a recent stable Rust toolchain and the platform dependencies needed by `eframe`.

```powershell
git clone https://github.com/badgujarkunal93-blip/rustpdf.git
cd rustpdf
cargo run
```

Run tests and build an optimized binary:

```powershell
cargo test --locked
cargo build --release --locked
```

The Windows release workflow builds the x64 executable, portable ZIP, and—when a `v*` tag is pushed—the Inno Setup installer and GitHub Release. The repository includes a non-Windows preview stub, but the published and runtime-verified release target is Windows x64.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl + K` | Open tool search |
| `Ctrl + O` | Open a PDF |
| `Ctrl + Z` / `Ctrl + Y` | Undo / redo in Organize PDFs |
| `Alt + Left` / `Alt + Right` | Navigate back / forward |
| `Esc` | Close a dialog or return home |
| `?` | Show the keyboard shortcut guide |

## License

RustPDF is distributed under the [MIT License](LICENSE).

## Changelog

### v0.1.0

- Initial public release with 29 PDF tools, batch operations for supported tools, native Windows previews, settings and local configuration, keyboard shortcuts, and Windows installer/portable packaging.
