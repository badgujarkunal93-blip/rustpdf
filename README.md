![RustPDF — Offline PDF toolkit. Your files stay on your device.](docs/images/readme.svg)

<p align="center">
  <a href="#download"><img src="docs/images/readme/nav-download.svg" width="94" alt="Download"></a>
  <a href="#inside-rustpdf"><img src="docs/images/readme/nav-screenshots.svg" width="106" alt="Screenshots"></a>
  <a href="#all-30-tools"><img src="docs/images/readme/nav-30.svg" width="78" alt="30 tools"></a>
  <a href="#build-from-source"><img src="docs/images/readme/nav-build.svg" width="60" alt="Build"></a>
  <a href="#privacy"><img src="docs/images/readme/nav-privacy.svg" width="72" alt="Privacy"></a>
  <a href="https://badgujarkunal93-blip.github.io/rustpdf/"><img src="docs/images/readme/nav-website.svg" width="94" alt="Website ↗"></a>
  <a href="LICENSE"><img src="docs/images/readme/nav-mit.svg" width="98" alt="MIT license"></a>
</p>

**RustPDF** brings 30 PDF tools to Windows, macOS, Android and Linux. Read, organize and export documents offline, without an account or upload.

## Download

<p align="center">
  <a href="https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.8/RustPDF-0.3.8-Setup-x64.exe"><img src="docs/images/readme/windows.svg" width="24%" alt="Download Windows x64   /   v0.3.8 Installer · EXE"></a>
  <a href="https://github.com/badgujarkunal93-blip/rustpdf/releases/download/desktop-v0.3.8/RustPDF-macOS-universal.dmg"><img src="docs/images/readme/macos.svg" width="24%" alt="Download macOS v0.3.8 for Apple Silicon and Intel (DMG)"></a>
  <a href="https://github.com/badgujarkunal93-blip/rustpdf/releases/download/android-v0.6.2/RustPDF-0.6.2-universal.apk"><img src="docs/images/readme/android.svg" width="24%" alt="Download Android 8+   /   v0.6.2 Universal APK"></a>
  <a href="https://github.com/badgujarkunal93-blip/rustpdf/releases/download/desktop-v0.3.8/RustPDF-linux-x64.tar.gz"><img src="docs/images/readme/linux.svg" width="24%" alt="Download Linux Ubuntu 24.04 x64   /   v0.3.8 Archive · TAR.GZ"></a>
</p>

<details>
<summary><strong>More downloads and installation guides</strong></summary>

[Portable ZIP](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.8/RustPDF-windows-x64-portable.zip) · [Standalone EXE](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.8/RustPDF-0.3.8-Standalone-x64.exe) · [Windows release notes](https://github.com/badgujarkunal93-blip/rustpdf/releases/tag/v0.3.8) · [Android release notes](https://github.com/badgujarkunal93-blip/rustpdf/releases/tag/android-v0.6.2) · [Android guide](https://github.com/badgujarkunal93-blip/rustpdf/blob/android-v0.6.2/android/README.md) · [macOS setup](#macos-setup) · [Linux setup](#linux-setup) · [All releases](https://github.com/badgujarkunal93-blip/rustpdf/releases) · [Verify your download](#verify-your-download)

**New in RustPDF v0.3.8 for Windows, Linux and macOS**

See when a newer release is available for your platform. Home also shows occasional announcements, GitHub star requests and app recommendations. You can turn announcements off while keeping update checks on.

- **Windows** — The installer adds Start Menu shortcuts and offers PDF integration. Choose the standalone executable to skip installation. The desktop binaries are unsigned, so Windows may show a publisher warning.
- **Android** — Open the signed APK and confirm installation. The same package works on ARM and x86 devices.

### macOS setup

[Download the universal DMG](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/desktop-v0.3.8/RustPDF-macOS-universal.dmg) for Apple Silicon and Intel (macOS 11+). [Verify its SHA-256](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/desktop-v0.3.8/SHA256SUMS.txt), open the disk image and drag RustPDF to Applications. This build is ad hoc signed and not notarized. If macOS blocks it, use **System Settings → Privacy & Security → Open Anyway** only after verifying the download.

### Linux setup

Run the following command, extract the archive and launch `./rustpdf` from the extracted folder.

```sh
sudo apt install poppler-utils libxkbcommon-x11-0 libgl1-mesa-dri libegl1 libgl1
```

### Verify your download

Compare the SHA-256 hash of the file you downloaded with its entry in the checksum list for [Windows](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/v0.3.8/SHA256SUMS.txt), [Android](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/android-v0.6.2/SHA256SUMS.txt) or [Linux and macOS](https://github.com/badgujarkunal93-blip/rustpdf/releases/download/desktop-v0.3.8/SHA256SUMS.txt).

<details>
<summary>Show checksum commands for Windows and Linux</summary>

Run the matching command from your downloads folder.

```powershell
Get-FileHash .\RustPDF-0.3.8-Setup-x64.exe -Algorithm SHA256
```

```sh
sha256sum RustPDF-linux-x64.tar.gz
```

</details>

</details>

## Inside RustPDF

| PDF viewer | Text editor |
| :---: | :---: |
| [![Garden Guide in the light viewer with tab navigation and zoom controls](docs/images/windows/view-light.png)](docs/images/windows/view-light.png) | [![Garden Guide heading selected in the dark editor with resize handles and font controls](docs/images/windows/editor-dark.png)](docs/images/windows/editor-dark.png) |
| Switch tabs, search and zoom. | Move and resize text, then export a copy. |

| Read on Android | Jump to a page | Find a tool |
| :---: | :---: | :---: |
| [![Android reader](android/screenshots/reader.png)](android/screenshots/reader.png) | [![Android page thumbnails](android/screenshots/pages.png)](android/screenshots/pages.png) | [![Android tool search](android/screenshots/tools.png)](android/screenshots/tools.png) |

<details>
<summary>More desktop screenshots</summary>

| Viewer in dark mode | Editor in light mode |
| --- | --- |
| [![PDF viewer in dark mode](docs/images/windows/view-dark.png)](docs/images/windows/view-dark.png) | [![Text formatting toolbar in light mode](docs/images/windows/editor-light.png)](docs/images/windows/editor-light.png) |

| Home | Organize pages |
| --- | --- |
| [![Home with an open PDF tab and quick actions](docs/images/windows/home-light.png)](docs/images/windows/home-light.png) | [![Reordering pages in Garden Guide](docs/images/windows/organize-light.png)](docs/images/windows/organize-light.png) |

| PDF to Images | Compress PDF |
| --- | --- |
| [![Image export settings and preview](docs/images/windows/export-light.png)](docs/images/windows/export-light.png) | [![Compression settings and preview](docs/images/windows/compress-light.png)](docs/images/windows/compress-light.png) |

</details>

## Features

![Merge selected pages into one PDF, compress to a target size, export pictures or pages, and place a signature image on a form.](docs/images/readme/features.gif)

<details>
<summary>Which tool should I use?</summary>

| What you need | How to do it |
| :--- | :--- |
| One PDF from several reports | In **Merge PDF**, reorder the files and enter a different page range for each one. |
| A smaller email attachment | In **Compress PDF**, set a target size or adjust image quality and resolution. |
| A figure for a presentation | Use **Extract PDF Images** for the embedded picture or **PDF to Images** for the whole page. |
| A signature on a form | In **Sign PDF**, drag your signature onto the line and resize it from a corner. This adds a visible image without digitally certifying the PDF. |

</details>

### All 30 tools

![RustPDF tool directory with icons for organizing, converting, signing and optimizing PDFs. Each tool is described below.](docs/images/readme/tools.png)

On desktop, press <kbd>Ctrl</kbd> + <kbd>K</kbd> to search tools. Star a tool to keep it in **Favorites**.

<details>
<summary><strong>Tool descriptions and desktop batch processing</strong></summary>

### Organize & split

- **View PDF** - Open documents in tabs, search, highlight and zoom. In Edit mode, select a text box to move, resize or reformat it, then export a new PDF.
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

RustPDF processes PDFs on your device. On Android, choose local storage to work offline. Cloud providers in the file picker may use their own connections.

| Platform | When RustPDF connects to GitHub |
| --- | --- |
| Windows | Checks for updates and announcements at startup and every 30 minutes while open. Change automatic installation or disable checks in **Settings → Privacy & About**. |
| Android | Checks for APK updates daily and announcements every 30 minutes on Home. You can turn these checks off separately. |
| Linux and macOS | Check for releases and announcements on startup and every 30 minutes while open. Download updates manually from the release link. |

**Windows 0.3.8 updates.** Installed x64 copies download updates in the background by default, verify the installer against GitHub’s SHA-256 digest and run Setup on exit. Windows may ask for administrator approval. Portable copies use manual downloads.

<details>
<summary>Announcements and optional star reminders</summary>

On desktop, select **Got it** to dismiss an announcement. For the star prompt, **Already starred** dismisses it permanently on this device and **Remind me later** postpones it for a week. Android schedules a reminder only if you ask for one. Checks contact GitHub without sending PDF contents, file names or device identifiers. GitHub receives normal connection information such as your IP address.

</details>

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

## Project layout

| Location | What you’ll find |
| --- | --- |
| [PDF engine](src/pdf_engine.rs) | Rust code shared by desktop and Android |
| [Android](android/README.md) | Reader controls, screenshots and build instructions |
| [Installer](installer/rustpdf.iss) | Windows installer configuration |
| [Website](docs/index.html) | Static HTML, CSS and JavaScript |

## Contributing

Read the [contributing guide](CONTRIBUTING.md) for setup, testing and pull requests.

[Report a bug](https://github.com/badgujarkunal93-blip/rustpdf/issues/new) with your platform, RustPDF version, steps to reproduce and expected result. Use a sample PDF with no private information. For code changes, run `cargo test --locked` before opening a pull request.

## License

RustPDF uses the [MIT license](LICENSE). The desktop app bundles a [Lucide icon subset](assets/lucide-LICENSE.txt).

## Paid promotion & sponsorship

Interested in a **paid advertisement, sponsored demo, or promotional collaboration**? [Open a paid-promotion inquiry](https://github.com/badgujarkunal93-blip/rustpdf/issues/new?title=Paid%20promotion%20inquiry) and include the proposed format, timing, and budget.

Please don’t post private payment details or personal information in a public issue. Arrange those details privately with the maintainer after initial contact.
