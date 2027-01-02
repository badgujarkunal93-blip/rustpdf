# RustPDF Android 0.6.3

Android 8 (API 26) and later. The universal APK supports ARM64, ARMv7, x86 and x86-64 and updates earlier signed releases. Debug builds use a separate application ID.

The first launcher visit offers a skippable tour. Tap a tab or slide the selector to switch sections. The default viewer prompt returns on a later cold launch unless RustPDF handles PDFs by default or you choose Don't show again. Android controls the final selection. Direct PDF opens skip setup.

<img src="screenshots/home.png" width="220" alt="Home"> <img src="screenshots/dark.png" width="220" alt="Dark theme"> <img src="screenshots/tools.png" width="220" alt="Search and categories">

## Reader

Open a PDF from another app to go straight to the reader. For multi-page PDFs, drag the edge handle to preview pages and release to jump. Tap it to enter a page number.

Home shows up to five recent PDFs when the file provider grants lasting read access. Reopening one restores the page and zoom. RustPDF stores the file reference, title and reading position locally and caches a thumbnail. Swipe either way to remove an entry or tap **Clear all**. Tap **Undo** within five seconds while still on Home to restore removed entries. Removing entries releases their saved access and clears their thumbnails without deleting the original PDFs.

A checkmark confirms when a copy finishes saving.

Tap the page once to hide or show the toolbar and system bars. Scroll continuously, pinch or double-tap to zoom, pan, or select Fit width from the overflow menu. Tap the filename or page counter to jump to a number. Use the thumbnail grid to browse pages. The four squares open the searchable tool catalog. The download arrow saves a PDF copy, extracts selected pages or converts to text or images. Back returns from a tool to the original page. Images to PDF needs image inputs. Additional documents or a signature image must be selected when needed.

Use **Home → Default PDF viewer** or **Reader → ⋯ → Set default PDF viewer**. Select a PDF and choose RustPDF and Always when prompted. If a different viewer already opens automatically, clear that app's defaults in Android Settings first. Android and the launching file manager control which choices appear. The activity accepts content URIs with the application/pdf MIME type.

<img src="screenshots/reader.png" width="220" alt="Reader"> <img src="screenshots/pages.png" width="220" alt="Page grid"> <img src="screenshots/actions.png" width="220" alt="Reader actions">

### Find, highlight and edit

Use the magnifying glass to search from the current page. Use the arrows to cycle through matches across pages. Highlight match adds the current result to your draft. Tap Highlight and drag your finger or stylus to mark a page, including scans. Use the arrows beside the pen to scroll, then tap the pen to resume. Undo appears in the top bar after the first edit.

Under Edit text, tap to add a text box or drag to size it. Replace lets you tap a supported horizontal text run and change its contents. The replacement fits the selected area using Helvetica. Complex, rotated or image-based text may be unavailable. Tap draft text to revise it. Use Undo to step back, then Save a copy to choose a new PDF. Reopen the copy to continue working. Highlights are part of the saved page content.

## Updates and announcements

Use **Home → Updates and announcements** to disable either check. Home checks GitHub for public announcements every 30 minutes while open and for stable Android releases daily. Dismiss announcements with ×. Links open only when tapped. Neither check sends PDF content, filenames or device identifiers.

## Optional GitHub reminder

After three successful PDF opens or saves, RustPDF can ask once on Home whether you want to support the project. Choose **No thanks** or dismiss the prompt to stop it. **Open GitHub** takes you to the repository, where you decide whether to tap Star. You can also use **Home → Star RustPDF on GitHub**.

**Remind me tomorrow** requests notification permission on Android 13 and later. If allowed, RustPDF schedules one quiet local reminder for roughly 24 hours later. Android may delay it, and restarting the device clears the alarm. No push service or account data is involved.

## Tools

Choose a tool or search by name. Star tools to save them in Favorites. Theme and favorites are stored locally. Short transitions respect the Android animator setting. The reader illustration and adaptive icon are native graphics. [Lucide icons](https://lucide.dev/license) are bundled as vector drawables with their license.

Use the system file picker. For offline work, select local storage. Internet access is used for GitHub releases and announcements. PDF processing stays on-device. No broad storage permission is requested. A selected cloud provider can use its own network connection. Save edits as a new copy. Check the result before discarding originals. Editing a signed PDF can invalidate its signature.

- Hold a page in Organize to drag it. Tap to rotate, move or remove. Apply order updates the editable page list. For example, 3:90,1 keeps page 3 turned clockwise and then page 1. Omitted pages are dropped. Merge and Images to PDF accept multiple files with drag ordering and move-up controls.
- Split, Extract PDF images and PDF to images create ZIP files. Split by pages per part, approximate size or bookmarks. For a single range use Extract PDF pages. Image export caps each page at 4 megapixels and 4096 pixels per edge. PDF to text needs a text layer.
- Sign PDF places a visual signature. Select a page and add an image. In the preview, tap or drag to position it, pinch or move the slider to resize, then tap Use position. Reopen Place signature to adjust it. Crop PDF lets you drag the corners of the first page to set margins for all pages. Check the saved output, especially for rotated pages and images with orientation metadata.
- Protect PDF uses the shared AES-256 implementation. Reader permission settings depend on reader support. Unlock requires a valid password for locked files.
- For redaction, tap Mark and drag rectangles over content, checking each affected page. Tap Pan to scroll again. Undo removes the most recent mark. The output is a new image-only PDF with black pixels in the selected areas. It loses links, text selection, forms and original metadata. Check the saved output before sharing. Cropping or removing pages is unsuitable for confidential redaction.
- The complete 30-tool catalog and option definitions live in [Tool.java](src/main/java/dev/rustpdf/Tool.java). Some desktop workflows have simpler controls. There is no full undo history or separate batch queue.

## Architecture and limits

Android Views communicate with private worker processes via Messenger. An isolated preview service receives read-only descriptors and renders one page at a time for the recycling reader and thumbnail grid. The client bitmap cache uses at most 10% of the app heap, capped at 8 MiB on low-memory devices and 14 MiB elsewhere. Low-memory devices include phones with up to 2,200 MiB RAM, up to 160 MiB app memory class, or the Android low-RAM flag. The page dimension cache holds up to 256 entries. The reader scales the visible area during zoom and requests sharper pixels after the gesture ends. The processing worker uses Android PdfRenderer for raster export and redaction. The other 27 tools use the desktop [PDF engine](../src/pdf_engine.rs) compiled as a Rust cdylib via [JNI](native/src/lib.rs). RasterWriter streams a fresh JPEG page at a time into the redacted PDF.

Inputs are copied to private cache with a 64 KiB buffer. Leave space for inputs, intermediate files and output. The app stages results before saving. Jobs are serialized. Preview, redaction and image export use individual page bitmap limits of 2.4, 3 and 4 megapixels. On low-memory devices each reader page is limited to 1.5 megapixels and 1,280 pixels wide. Image inputs are limited to 24 megapixels each. These limits do not cap total memory. The Rust engine can hold entire PDF object graphs and decoded images in memory. Work is scoped to the activity and does not resume after process death. Cleanup runs on exit from the workspace and next launch. A provider failure during the final copy can leave partial output.

## Build on Windows

Install JDK 17 or 21, Android SDK 37.0 and Build Tools 37.0.0, NDK 28.2.13676358, Rust stable and PowerShell. Set ANDROID_HOME or use the default SDK directory under LOCALAPPDATA. From this directory run

~~~powershell
rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
./gradlew.bat assembleDebug lintRelease
./gradlew.bat connectedDebugAndroidTest
~~~

Gradle runs build-native.ps1 for all four ABIs, generates dependency notices from locked sources and packages the libraries. Run connected tests with an emulator or test phone. The test runner installs a debug variant that cannot replace a release signed with a different key.

## Signing and updates

Before copying an APK to `dist`, the release script checks the signature, pinned certificate, package, version, SDK levels, release mode and four native libraries. To verify an existing APK without a private key, run `./verify-release.ps1 -Apk ../dist/RustPDF-0.6.3-universal.apk` from this directory. A new signing identity requires an explicit review of the certificate fingerprint in `verify-release.ps1` and upgrade compatibility.

Run ./release.ps1 under the original Windows account. It uses the existing key in the user profile under .android/rustpdf-release and writes one signed universal APK to dist. The password is encrypted with Windows DPAPI. Do not commit the key, its password or any secrets. Securely back up the PKCS12 file and store its password separately in a password manager. A copy of the DPAPI file alone may be unusable on another account or machine. Use -Initialize only for a new signing identity. A different key cannot update this installation. Increase versionCode for future releases.

Certificate SHA-256 fingerprint

~~~
0c4a7bab5226eba8a7286e6b55618ec6e683fdce70284857a1ab91d4ad56feec
~~~

## Validation

The x86-64 emulator matrix covers Android 8.0 (API 26, Pixel 2), Android 15 (API 35, Pixel 6 and Pixel Tablet) and Android 16 (API 36, Pixel 6). Tests cover one generated fixture per tool, opening all tool screens, zoom gestures, placement controls and opening an ordinary PDF immediately after a password-protected one.

Run `./gradlew.bat connectedDebugAndroidTest` from this directory on Windows with a dedicated emulator. The GitHub Actions device jobs use the same debug APKs across the matrix. A signed build opened an external 120-page file. Dragging page 1 after page 2 and saving preserved all 120 pages in the requested order, verified with PyMuPDF. Tests do not cover every option or malformed file. Before public distribution, test actual ARM devices, Android 17, low memory, large scans, interruption, complex forms, signed inputs, multilingual text and independent redaction review.

## Android updates

Increment versionCode and versionName, then run ./release.ps1 using the same signing key. Publish a stable GitHub release tagged android-v0.6.3 for version 0.6.3 with RustPDF-0.6.3-universal.apk attached. Substitute the new version in both names. Standard v0.6.3 tags also work. Starting with 0.5.4 the launcher checks recent releases daily. Users confirm installation in Android.
