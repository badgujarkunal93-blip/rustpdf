<div align="center">
  <img src="docs/images/rustpdf.png" alt="" width="76">
  <h1>RustPDF</h1>
  <p><strong>Offline PDF tools for Android, Windows and Linux.</strong> Built in Rust and released under the MIT license.</p>
  <p>
    <a href="https://github.com/badgujarkunal93-blip/rustpdf/releases/download/android-v0.5.4/RustPDF-0.5.4-universal.apk"><img alt="Download for Android" src="https://img.shields.io/badge/Android-v0.5.4-147c70?style=for-the-badge"></a>
    <a href="https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.1/RustPDF-0.3.1-Setup-x64.exe"><img alt="Download for Windows x64" src="https://img.shields.io/badge/Download-Windows_x64-5146db?style=for-the-badge"></a>
    <a href="https://github.com/badgujarkunal93-blip/rustpdf/releases/tag/v0.3.1"><img alt="Release notes" src="https://img.shields.io/badge/Release_notes-v0.3.1-147c70?style=for-the-badge"></a>
  </p>
  <p><a href="https://badgujarkunal93-blip.github.io/rustpdf/">Website</a> · <a href="#download">Downloads</a> · <a href="#features">Tool directory</a> · <a href="#contributing">Contribute</a></p>
</div>

[![RustPDF v0.2.0 organizer showing original page 3 moved to position 2, a large preview, Zoom in, Save and Save as copy](docs/images/organize.png)](docs/images/organize.png)

Open a PDF, drag pages into order, then compress the result for email. RustPDF processes documents on your device. You can work offline without an account.

## Download

| Download | Choose this for |
| --- | --- |
| [**Android v0.5.4 universal APK**](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/android-v0.5.4/RustPDF-0.5.4-universal.apk) | Android 8.0 or newer. Open the signed APK and confirm installation. [Release notes and checksum](https://github.com/badgujarkunal93-blip/rustpdf/releases/tag/android-v0.5.4) |
| [**Windows installer**](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.1/RustPDF-0.3.1-Setup-x64.exe) | Start Menu shortcuts and optional PDF integration |
| [Portable ZIP](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.1/RustPDF-windows-x64-portable.zip) | A folder with the app, documentation and licenses |
| [Standalone EXE](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.1/RustPDF-0.3.1-Standalone-x64.exe) | Running the app directly without installing |
| [Linux archive](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.2.0/RustPDF-linux-x64.tar.gz) | Ubuntu 24.04 x64. Install `poppler-utils` and `libxkbcommon-x11-0`, extract the archive and run `./rustpdf`. |

The desktop binaries are unsigned. Windows may show a publisher warning. [Check Windows SHA-256 hashes](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.1/SHA256SUMS.txt), [check Linux SHA-256 hashes](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.2.0/SHA256SUMS.txt) or [view the latest release](https://github.com/badgujarkunal93-blip/rustpdf/releases/tag/v0.3.1).

## What's new in Windows v0.3.1

Open one PDF from Home to read it with a compact toolbar and sharper text. Use **Contents** for thumbnails and **Tools** to return to the tool library. In Organize, drag selected pages together or export them as PDF, PNG, JPEG or text. Exports protect the original PDF.

RustPDF checks GitHub for new Windows releases at startup, at most once a day after a successful check. Disable checks in Settings under Privacy & About. PDF files stay on your device. Choose **I already gave a star** to hide the startup reminder permanently, or **Remind me later** to see it next launch.

## Inside RustPDF v0.2.0

The organizer above shows **Blue ridge** moved from page 3 to page 2. Zoom in to check the text, then choose **Save** to confirm replacing the original or **Save as copy** to keep both versions.

| View PDF | PDF to Images |
| --- | --- |
| [![Alpine Trails in the PDF viewer](docs/images/view.png)](docs/images/view.png) | [![Page preview and PNG, JPG and DPI controls](docs/images/export.png)](docs/images/export.png) |
| Browse the document and jump between sections. | Export pages as PNG or JPG on Windows and Linux. |

| Home | Compress PDF |
| --- | --- |
| [![Home with search and quick actions](docs/images/home.png)](docs/images/home.png) | [![PDF preview and compression controls](docs/images/compress.png)](docs/images/compress.png) |
| Open a PDF or find a tool. | Choose a compression level or set a target size. |

Press **Ctrl + K** to search tools. Hover over a tool and click the star to keep it in Favorites.

## Features

<details>
<summary><strong>Explore all 30 tools and batch processing</strong></summary>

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

</details>

## Build from source

For Windows x64, install [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload and a Windows SDK. Install [Rust via rustup](https://rustup.rs/) using the default MSVC toolchain. Then run these commands in PowerShell.

```powershell
git clone https://github.com/badgujarkunal93-blip/rustpdf.git
cd rustpdf
cargo test --locked
cargo build --release --locked
.\target\release\rustpdf.exe
```

If the executable has no icon, check the build warnings. `build.rs` looks for the Windows SDK resource compiler (`rc.exe`) first, then MinGW-w64's `windres.exe`. If neither is available, the build skips the icon and version information.

<details>
<summary>Package a Windows build</summary>

To match the portable ZIP, place `target\release\rustpdf.exe`, `assets\rustpdf.ico` `README.md`, `LICENSE` and `assets/lucide-LICENSE.txt` together at the root of the archive.

For an installer, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run the following from the repository root after the release build. The installer is written to `dist\`.

```powershell
& "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe" installer\rustpdf.iss
```

</details>

**Linux** builds and tests run in CI with `cargo build --locked` and `cargo test --locked`. Install Poppler's `pdftoppm` for offline previews, the PDF viewer and PNG/JPEG export and the X11 keyboard library for desktop startup. On Ubuntu or Debian, run `sudo apt install poppler-utils libxkbcommon-x11-0 libgl1-mesa-dri libegl1 libgl1`. Windows uses its built-in renderer and needs no additional packages.

## Desktop safety and release checks (development branch)

Redaction creates an image-only copy of every page. It discards searchable text, forms, links, document metadata and digital signatures. The original remains sensitive. Keep it separate and inspect every exported page before sharing. The desktop exporter limits the long edge to roughly 3,000 pixels and rejects more than 256 MiB of compressed page images.

Run the following checks from the repository root before packaging.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo audit --file Cargo.lock
cargo audit --file android/native/Cargo.lock
```

The last two commands require cargo-audit. To stress test repeated redaction and concurrent text exports with cancellation and retry, set `RUSTPDF_STRESS_ROUNDS` to a value between 1 and 1000 and run `cargo test --locked repeated_document_operations -- --nocapture`. The tests verify each output and check that the sources remain unchanged. The redaction test reports median and 95th percentile times. Run `cargo test --locked tests::regression` for the multi-tool workflow and rendered color, rotation and masking checks.

Run `cargo audit --file Cargo.lock` before release. The desktop lockfile uses zbus 5.19.1 with the [upstream header parsing fix](https://github.com/z-galaxy/zbus/pull/2267). Track [RustSec's version correction](https://github.com/RustSec/advisory-db/pull/3841) and keep the audit enabled.

Pushes to `rollout/windows-android-*` check the Windows dependency graph with `cargo deny --locked --target x86_64-pc-windows-msvc --config .github/deny.toml check --warn unmaintained advisories` (cargo-deny 0.22.3). Android always uses its full lockfile. Pull requests, main, manual runs and release tags still require the full desktop lockfile audit.

- `compat/paste` forwards the macro names required by `rav1e` and `metal` to `pastey`. Run `cargo test --locked --test avif` after changing the encoder or removing the adapter.
- `ttf-parser` is used by `ab_glyph` through `owned_ttf_parser` for text rendering. Track the [Skrifa migration](https://github.com/alexheretic/ab-glyph/pull/122).
- `zbus_names`, `zvariant` and `zvariant_derive` are part of the zbus 5 stack used for Linux accessibility and desktop portals. Check AccessKit, AT-SPI and portal support together before moving to zbus 6.

The normal test suite checks AccessKit button labels and the upstream D-Bus XML parser. Run `cargo test --locked --test accessibility_xml` to check XML separately. The previous local XML patch is no longer required.

Two optional tests use local samples outside the repository. To include them, put `UHV-II_Lab_Test_Reports.pdf` and `Screenshot (652).png` through `Screenshot (662).png` in the repository's parent directory and run `cargo test --locked -- --include-ignored`. Never upload private samples as CI artifacts.

On Windows, run `./gradlew.bat assembleDebug assembleDebugAndroidTest lintDebug connectedDebugAndroidTest` from `android` with a test emulator attached. See [Android build requirements](android/README.md).

### Signing a Windows release

CI creates unsigned draft packages. For signed Windows packages, run `./installer/sign-release.ps1 -Thumbprint <certificate-thumbprint> -TimestampServer <HTTPS-RFC3161-URL>` on a trusted workstation with Inno Setup 6, the Windows SDK's SignTool on PATH, and a valid code-signing certificate and private key in the current user's certificate store. The script stages the signed app, checks the signatures and timestamps, and writes checksums under `dist/signed-<version>`. Only use artifacts from a successful run. Replace the unsigned Windows draft assets and regenerate the combined checksum list before publishing. Test a clean install, an upgrade from the previous released version, and uninstall on a disposable Windows machine.

## Contributing

Bug reports, documentation fixes and focused pull requests are welcome. Include steps to reproduce issues and run `cargo test --locked` before submitting changes.

The [website](docs/index.html) uses plain HTML, CSS and JavaScript. The desktop app bundles a [Lucide icon subset](assets/lucide-LICENSE.txt).

## Paid promotion & sponsorship

Interested in a **paid advertisement, sponsored demo, or promotional collaboration**? [Open a paid-promotion inquiry](https://github.com/badgujarkunal93-blip/rustpdf/issues/new?title=Paid%20promotion%20inquiry) and include the proposed format, timing, and budget.

Please don’t post private payment details or personal information in a public issue. Arrange those details privately with the maintainer after initial contact.
