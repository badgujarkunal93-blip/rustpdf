![RustPDF — Offline PDF toolkit. Your files stay on your device.](docs/images/readme.svg)

<p align="center">
  <a href="#download"><strong>Download</strong></a> ·
  <a href="#inside-rustpdf">Screenshots</a> ·
  <a href="#features">30 tools</a> ·
  <a href="#build-from-source">Build</a> ·
  <a href="https://badgujarkunal93-blip.github.io/rustpdf/">Website</a> ·
  <a href="LICENSE">MIT license</a>
</p>

**RustPDF** lets you read, rearrange and export PDFs offline on Windows, Android and Linux. Drag a misplaced scan back into order, merge it with another file and shrink the result for email. You can do it all without an account or an upload.

## Download

| Platform | Get RustPDF | Other options |
| :--- | :--- | :--- |
| Windows x64 | [**Install v0.3.6**](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.6/RustPDF-0.3.6-Setup-x64.exe) | [Portable ZIP](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.6/RustPDF-windows-x64-portable.zip) · [Standalone EXE](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.6/RustPDF-0.3.6-Standalone-x64.exe) |
| Android 8+ | [**Universal APK v0.6.1**](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/android-v0.6.1/RustPDF-0.6.1-universal.apk) | [Android guide](https://github.com/badgujarkunal93-blip/rustpdf/blob/android-v0.6.1/android/README.md) |
| Ubuntu 24.04 x64 | [**Linux archive v0.2.0**](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.2.0/RustPDF-linux-x64.tar.gz) | [Setup instructions](#linux-setup) |

**[Android 0.6.1](https://github.com/badgujarkunal93-blip/rustpdf/releases/tag/android-v0.6.1)** adds an optional GitHub star prompt. You can also open **Home → Star RustPDF on GitHub** at any time. A reminder is scheduled only if you ask for it.

<details>
<summary>Installation notes, SHA-256 checksums and release history</summary>

- **Windows** — The installer adds Start Menu shortcuts and offers PDF integration. Choose the standalone executable to skip installation. The desktop binaries are unsigned, so Windows may show a publisher warning.
- **Android** — Open the signed APK and confirm installation. The same package works on ARM and x86 devices.

### macOS preview

One universal DMG targets Apple Silicon and Intel Macs running macOS 11 or later.
Download the `macos-universal` artifact from a successful CI & Release run, extract it,
open the DMG and drag RustPDF to Applications. The preview has only an ad hoc
signature and is not notarized. If macOS blocks first launch, verify the source
before using **System Settings → Privacy & Security → Open Anyway**.

To build locally with Xcode Command Line Tools and Rust installed via rustup, run

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
bash installer/build-macos.sh
```

The output is `dist/RustPDF-macOS-universal.dmg`. Previews and image export use
Core Graphics. Press Command+O to open a PDF.

### Linux setup

Run the following command, extract the archive and launch `./rustpdf` from the extracted folder.

```sh
sudo apt install poppler-utils libxkbcommon-x11-0 libgl1-mesa-dri libegl1 libgl1
```

Compare your download with the SHA-256 checksums for [Windows](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.6/SHA256SUMS.txt), [Android](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/android-v0.6.1/SHA256SUMS.txt) or [Linux](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.2.0/SHA256SUMS.txt). [Browse all releases](https://github.com/badgujarkunal93-blip/rustpdf/releases).

</details>

## Inside RustPDF

[![Desktop organizer with Blue ridge moved from page 3 to page 2 and a full-page preview](docs/images/organize.png)](docs/images/organize.png)

**Fix a scan without losing the original.** In this desktop example, *Blue ridge* started on page 3. Drag its thumbnail to the second slot, check the preview and choose **Save as copy**. Choose **Save** to confirm replacing the original.

| Read on Android | Jump to a page | Find a tool |
| :---: | :---: | :---: |
| [![Android reader](android/screenshots/reader.png)](android/screenshots/reader.png) | [![Android page thumbnails](android/screenshots/pages.png)](android/screenshots/pages.png) | [![Android tool search](android/screenshots/tools.png)](android/screenshots/tools.png) |

On Android, tap the page counter to jump straight to a page. Use the download arrow to extract pages or export images. When you return from a tool, the reader takes you back to your place.

<details>
<summary>More desktop screenshots · v0.2.0</summary>

| View PDF | PDF to Images |
| --- | --- |
| [![Alpine Trails in the PDF viewer](docs/images/view.png)](docs/images/view.png) | [![Page preview and PNG, JPG and DPI controls](docs/images/export.png)](docs/images/export.png) |
| Browse the document and jump between sections. | Export pages as PNG or JPG on Windows and Linux. |

| Home | Compress PDF |
| --- | --- |
| [![Home with search and quick actions](docs/images/home.png)](docs/images/home.png) | [![PDF preview and compression controls](docs/images/compress.png)](docs/images/compress.png) |
| Open a PDF or find a tool. | Choose a compression level or set a target size. |

</details>

## Features

| What you need | How to do it |
| :--- | :--- |
| One PDF from several reports | In **Merge PDF**, reorder the files and enter a different page range for each one. |
| A smaller email attachment | In **Compress PDF**, set a target size or adjust image quality and resolution. |
| A figure for a presentation | Use **Extract PDF Images** for the embedded picture or **PDF to Images** for the whole page. |
| A signature on a form | In **Sign PDF**, position a signature image on the page. This adds a visible mark, not a digital certificate. |

On desktop, press <kbd>Ctrl</kbd> + <kbd>K</kbd> to search tools. Star a tool to keep it in **Favorites**.

<details>
<summary><strong>All 30 tools and desktop batch processing</strong></summary>

### Organize & split

- **View PDF** - Read-only viewer for the active PDF with a table-of-contents and thumbnail sidebar, zoom, fit to width/page, view-only rotation, continuous scrolling, and full screen. Shortcuts: `+`/`-` zoom, `0` fit width, `F` toggle fit width/page, `F11` full screen, `Home`/`End` first/last page.
- **Organize PDFs** — Open a PDF from Home to preview it beside draggable thumbnails. Zoom in to compare text, rotate or delete pages, and undo or redo edits. **Save** (Ctrl+S) asks before replacing the original. **Save as copy** keeps the original unchanged.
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

- **Sign PDF** — Drag a signature image on the preview and resize it with the corner handles.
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

Desktop batch mode is available for supported operations, including compression, rotation, unlocking, metadata removal, and watermarking.

</details>

## Privacy

RustPDF processes PDFs locally. Windows and Android contact GitHub to check for updates. Windows checks GitHub for updates and announcements on startup and every 30 minutes while open. Installed x64 copies download updates in the background by default and run Setup on exit. Disable automatic installation or all checks in **Settings → Privacy & About**. RustPDF verifies the installer against the SHA-256 digest from GitHub. Windows may ask for administrator approval. Portable copies use manual downloads. Announcements and the optional GitHub star prompt appear on Home. Dismiss announcements with **Got it**. Choose **Already starred** to dismiss it permanently on this device or **Remind me later** to wait a week. On Android, choose local storage for offline work. A cloud provider in the file picker may use its own connection.

## Build from source

[Android build guide](android/README.md#build-on-windows) · [Shared Rust PDF engine](src/pdf_engine.rs)

<details>
<summary>Windows x64 · build and package</summary>


For Windows x64, install [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload and a Windows SDK. Install [Rust via rustup](https://rustup.rs/) using the default MSVC toolchain. Then run these commands in PowerShell.

```powershell
git clone https://github.com/badgujarkunal93-blip/rustpdf.git
cd rustpdf
cargo test --locked
cargo build --release --locked
.\target\release\rustpdf.exe
```

If the executable has no icon, check the build warnings. `build.rs` looks for the Windows SDK resource compiler (`rc.exe`) first, then MinGW-w64's `windres.exe`. If neither is available, the build skips the icon and version information.

### Package a Windows build

To match the portable ZIP, place `target\release\rustpdf.exe`, `assets\rustpdf.ico`, `README.md`, `LICENSE` and `assets/lucide-LICENSE.txt` together at the root of the archive.

For an installer, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run the following from the repository root after the release build. The installer is written to `dist\`.

```powershell
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" installer\rustpdf.iss
```

</details>

<details>
<summary>Linux · build and test</summary>

Install [Rust](https://rustup.rs/) and the dependencies listed under [Linux setup](#linux-setup). Poppler provides `pdftoppm` for previews, reading and image export.

```sh
git clone https://github.com/badgujarkunal93-blip/rustpdf.git
cd rustpdf
cargo test --locked
cargo run --locked
```

</details>

## Contributing

[Report a bug](https://github.com/badgujarkunal93-blip/rustpdf/issues/new) with your platform, RustPDF version, steps to reproduce and expected result. Use a sample PDF with no private information. For code changes, run `cargo test --locked` before opening a pull request.

The [website](docs/index.html) uses plain HTML, CSS and JavaScript. The desktop app bundles a [Lucide icon subset](assets/lucide-LICENSE.txt).

## Paid promotion & sponsorship

Interested in a **paid advertisement, sponsored demo, or promotional collaboration**? [Open a paid-promotion inquiry](https://github.com/badgujarkunal93-blip/rustpdf/issues/new?title=Paid%20promotion%20inquiry) and include the proposed format, timing, and budget.

Please don’t post private payment details or personal information in a public issue. Arrange those details privately with the maintainer after initial contact.
