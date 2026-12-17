[Español](README.md) · **English**

<p align="center"><img src="app/icons/128x128@2x.png" alt="PDFlamingo logo: a flamingo whose body is a PDF document" width="112"></p>
<h1 align="center">PDFlamingo: offline PDF editor and toolkit</h1>
<p align="center">Over 40 tools to merge, split, compress, convert, edit and sign PDF files on your own device, without uploading them. Free and open source.</p>
<p align="center"><a href="https://github.com/javiers2004/PDFlamingo/releases/latest"><b>Download for Windows</b></a></p>

![PDFlamingo PDF editor showing biology notes with highlighted text, a sticky note and a formula](tiendas/capturas/microsoft/2-apuntes.png)

PDFlamingo is a **free, local alternative to iLovePDF, Smallpdf and other online PDF services**. It covers what those services usually offer, but your documents stay on your computer: no account, no ads and no AI services. It is also an editor designed for **taking notes on PDF files**. It is built with Rust and Tauri, and runs on Windows, Linux and Android.

> The interface is currently available in Spanish only.

## PDF tools

| Category | What you can do |
|---|---|
| **Organize PDF** | Merge PDF, split PDF by pages or by content, extract, delete and reorder pages, scan to PDF |
| **Optimize PDF** | Compress PDF, repair damaged PDF, OCR |
| **Convert to PDF** | JPG to PDF, Word to PDF, Excel to PDF, PowerPoint to PDF, HTML to PDF |
| **Convert from PDF** | PDF to Word, PDF to Excel, PDF to PowerPoint, PDF to JPG, PDF to PDF/A, PDF to text, PDF to Markdown |
| **Edit PDF** | Add text and images, rotate, crop, page numbers, watermark, fill in and create forms |
| **Security and signing** | Sign by hand or with a digital certificate, validate signatures, password-protect, unlock, redact, compare, validate PDF/A |
| **Notes and study** | Notebooks, note margins, several pages per sheet, collect highlights, create a table of contents |

It also includes a PDF reader and workflows that chain several tools in one step.

The note-taking editor adds text, sticky notes, comments, images, audio, links, attachments, tables, LaTeX formulas, stickers, drawings, shapes, highlights and new pages. Everything you add stays editable.

## Platforms

| Platform | Status |
|---|---|
| Windows | Tested on Windows 11 |
| Linux | Tested on Ubuntu 24.04 |
| Android | Tested on an Android 16 emulator, not on a physical phone |
| macOS, iPhone and iPad | Code and scripts ready, not built or tested |

Some features depend on the system. Word, Excel and PowerPoint to PDF need Microsoft Office on Windows or LibreOffice, and are not available on Android. OCR is not available on Android either.

## Install on Windows

1. Download the `.zip` from the [latest release](https://github.com/javiers2004/PDFlamingo/releases/latest).
2. Extract the whole folder.
3. Open `pdflamingo.exe`. No installation needed.

The program is not signed, so Windows may show "Windows protected your PC". Choose **More info** and **Run anyway** only if you downloaded it from this page.

### Build from source

Install [Rust](https://rustup.rs) with the `stable-x86_64-pc-windows-gnu` toolchain, and add MinGW-w64 to your PATH.

```powershell
git clone https://github.com/javiers2004/PDFlamingo.git
cd PDFlamingo
cargo build --release
Copy-Item recursos\pdfium.dll target\release
.\target\release\pdflamingo.exe
```

`pdfium.dll` and `WebView2Loader.dll` must be next to the executable. The build puts the second one there.

## When does it use the network?

Only when you ask for it:

- **HTML to PDF** with a web address downloads that page.
- **Timestamping** a digital signature, if enabled, sends a hash of the signature, not the document.
- **Scanning with your phone** opens a secret address on your local network. It closes when you leave the tool or after 20 minutes.

Known limitations, keyboard shortcuts and more details are in the [Spanish README](README.md).

## License

PDFlamingo is released under the [MIT License](LICENSE).

Third-party components keep their own licenses. Library licenses are in [app/ui/legal/licencias.txt](app/ui/legal/licencias.txt), and PDFium licenses in [recursos/licencias-pdfium](recursos/licencias-pdfium).
