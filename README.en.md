<div align="center">

<img src="docs/logo.png" width="112" alt="Fichero logo">

# Fichero

**The Mac and Windows app for the Fichero A4 thermal printers sold at Action.**<br>
Direct Bluetooth, no driver, no account, no Internet.

[Français](README.md) · **English**

[![Download for Mac](https://img.shields.io/badge/Download-Mac-15181d?style=for-the-badge&logo=apple&logoColor=white)](https://github.com/Dilaaw/fichero-desktop/releases/latest/download/Fichero-mac.dmg)
[![Download for Windows](https://img.shields.io/badge/Download-Windows-007eac?style=for-the-badge)](https://github.com/Dilaaw/fichero-desktop/releases/latest/download/Fichero-windows.exe)

[![build](https://github.com/Dilaaw/fichero-desktop/actions/workflows/build.yml/badge.svg)](https://github.com/Dilaaw/fichero-desktop/actions/workflows/build.yml)
[![version](https://img.shields.io/github/v/release/Dilaaw/fichero-desktop?label=version&color=007eac)](https://github.com/Dilaaw/fichero-desktop/releases/latest)
[![MIT licence](https://img.shields.io/badge/licence-MIT-15181d)](LICENSE)

<img src="docs/printing.webp" width="820" alt="The Fichero A4 printer, in 3D, prints a “For sale” poster">

</div>

> [!NOTE]
> Independent project, not affiliated with Fichero, Karsten International or Action.

## Compatible printers

| Printer | Bluetooth name | Status |
|---|---|---|
| **Fichero A4, model 6181** | `FICHERO_6181` | ✅ Compatible |
| Other Fichero A4 printers (5622, 6897, L81) | varies | ⚠️ Untested, not supported yet |
| Fichero 5836 label printer (D11s) | `FICHERO_5836` | ❌ See [fichero-printer](https://github.com/0xMH/fichero-printer) |

The app shows the model number next to the printer's name. Is your A4 model not supported? [Report it](https://github.com/Dilaaw/fichero-desktop/issues) with its Bluetooth name.

## Install

|  | Mac | Windows |
|---|---|---|
| **File** | [Fichero-mac.dmg](https://github.com/Dilaaw/fichero-desktop/releases/latest/download/Fichero-mac.dmg) | [Fichero-windows.exe](https://github.com/Dilaaw/fichero-desktop/releases/latest/download/Fichero-windows.exe) |
| **System** | macOS 13 or later, Apple Silicon and Intel | Windows 10 or 11, 64-bit |
| **Setup** | Drag Fichero to Applications | None, just run the file |

The app isn't signed with a paid developer account, so your system asks you to confirm the first time you open it.

- **Mac**: open Fichero, dismiss the message, then go to *System Settings › Privacy & Security* and click **Open Anyway**. Then allow Bluetooth.
- **Windows**: in the blue window, click **More info**, then **Run anyway**.

Turn the printer on: the app finds it and connects by itself. You don't need to add it in your computer's Bluetooth settings.

The app is in English or French, depending on your computer. You can change this in Settings.

> [!IMPORTANT]
> The Windows version is new. It is built and tested automatically, but **the Bluetooth connection on Windows has not been tried with a real printer yet**. Feedback is welcome.

## What it does

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/home-dark.webp">
  <img src="docs/home-light.webp" alt="Home: ready-to-fill templates">
</picture>

<br>

- **Ready-to-fill templates**: list, letter, poster, Wi-Fi, parcel, shipping slip, delivery note, week, notebook, labels, price, addresses, menu, banner.
- **Full editor**: text, images, shapes, tables, QR codes, EAN-13 and Code 128 barcodes, freehand drawing. Multiple pages, alignment guides, undo.
- **Your files**: PDF, images, text, plus Word, RTF and OpenDocument on Mac. Open them or drop them into the window.
- **Batches**: an Excel or CSV spreadsheet gives one copy per row, for price labels, addresses or shipping slips.
- **Sharp photos in black and white**: dithering, with adjustable brightness and contrast.
- **Accurate preview**: what you see is exactly what the print head prints, then the 3D printer follows the real progress.
- **Several printers**: each has its own name, and the last one used is picked up again when the app opens.
- **Export** to PDF and PNG, light and dark themes.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/editor-dark.webp">
  <img src="docs/editor-light.webp" alt="Editor: a shipping slip with a barcode">
</picture>

<br>

### Mac and Windows

|  | Mac | Windows |
|---|:---:|:---:|
| Editor, templates, batches, export | ✅ | ✅ |
| PDF, PNG, JPEG, WebP, SVG, TIFF, text | ✅ | ✅ |
| HEIC | ✅ | If Windows can read it |
| Word, RTF, OpenDocument | ✅ | Save as PDF first |
| Printing from other apps | *PDF* menu of the *Print* window, turned on in Settings | — |

On a phone, use the manufacturer's app, Luck Jingle.

### Paper

| Choice | When |
|---|---|
| Sheet | Sheets, labels or fan-fold paper; the printer feeds to the next page |
| Roll | Continuous roll; stops after the content, or at a fixed length |
| Tattoo | Transfer paper; the image is mirrored automatically |

| Paper | Sizes, in millimetres |
|---|---|
| Sheet | A4, A5, A6, Letter, Legal, 200 × 200, 150 × 150, 100 × 150, 100 × 100, 58 × 40 |
| Roll | 210, 148, 105, 102, 72, 58, 50, 48 |
| Custom | 13 to 216 wide, 13 to 2000 long |

The head prints 206 mm wide. Narrower paper goes in the middle of the guide, or on one side with “Position”. A4 has been checked on the device; rolls, small sizes and tattoo paper follow the same protocol but have not been tried yet.

### Batches

Open a spreadsheet (`.xlsx`, `.csv`) from “Batch” in the page panel, or drop it into the window. Click a column to place it on the page; in a text or a code, it is written `{Name}`.

Values look the way they do in Excel: prices, dates, postcodes. Only the first visible sheet is read, without its hidden rows and columns, up to 2,000 rows. When printing, a column of small whole numbers can set the quantity for each row, and a barcode that can't be made is reported.

## Privacy

No account, no statistics, no Internet connection. Documents stay on your computer:

- Mac: `~/Library/Application Support/Fichero`
- Windows: `%APPDATA%\Fichero`

## Development

The app is a single Rust executable. The interface, in JavaScript with no dependencies, is embedded in it and displayed by the system's web view. Code comments are in French.

```sh
cargo run --bin fichero                 # the app
./build.sh install                      # Mac: builds Fichero.app and puts it in Applications
./build.sh dmg                          # Mac: Apple Silicon and Intel, in a .dmg
cargo build --release                   # Windows: target\release\fichero.exe
```

You need [Rust](https://rustup.rs) and, on Windows, Microsoft's [C++ build tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/).

```sh
cargo test
cargo run --example serve /tmp/data     # interface on http://127.0.0.1:4181, simulated printer
cargo run --example status              # printer status
cargo run --example calibrate           # 5 cm test strip
cargo run --example trace 200 0 0       # raw exchanges, blank page
```

| File | Role |
|---|---|
| `src/ble/` | Bluetooth: CoreBluetooth on Mac, WinRT on Windows |
| `src/printer.rs` | Protocol and print queue |
| `src/import/` | PDF, documents, images and fonts, per system |
| `src/table.rs` | Excel and CSV spreadsheets, no dependencies |
| `src/codes.rs` | QR, EAN-13, Code 128 |
| `src/lang.rs`, `ui/js/en.js` | Language detection and English texts |
| `src/api.rs`, `src/store.rs` | Internal routes and documents |
| `src/main.rs`, `src/shell/` | Window and integration, per system |
| `ui/js/solid.js`, `ui/js/machine.js` | 3D engine (WebGL 2) and 3D printer |
| `ui/` | Interface |

<details>
<summary><b>Printer protocol</b></summary>

Service `FF00`: write `FF02`, replies `FF01`, flow control `FF03` (`01 n` grants n packets, `02 lo hi` sets their size). Head of 1648 dots (206 bytes per line), 8 dots/mm.

| Bytes | Role |
|---|---|
| `10 FF 40` | Status: `01` busy, `02` cover, `04` paper, `08` battery, `10`/`40` overheating, `20` charging |
| `10 FF 50 F1` · `10 FF 20 F1` | Battery · version |
| `10 FF 10 00 nn` · `10 FF 11` | Set · read the density (0 to 4) |
| `10 FF 12 hh ll` · `10 FF 13` | Set · read auto power-off (minutes) |
| `10 FF 10 03 nn` | Paper: 1 roll, 3 sheet, 4 tattoo |
| `00` × 12 · `10 FF FE 01` | Wake up · start |
| `1D 76 30 00 xL xH yL yH` + data | Image, 1 = black |
| `1D 0C` · `10 FF FE 45` | Next page · end |

End of page: on a roll, the printer replies `OK` or `AA`. With sheets it replies nothing: the status stays at `01` while the paper feeds, then the printer sends `FE 02` and returns to `00`.

</details>

## Thanks

Protocol cross-checked with [0xMH/fichero-printer](https://github.com/0xMH/fichero-printer), [WowkDigital/fichero_printer_WD](https://github.com/WowkDigital/fichero_printer_WD) and [Scho2x/fichero-studio](https://github.com/Scho2x/fichero-studio), then verified on the device. Printer shape based on the [Action manual](https://asset.action.com/image/upload/v1730449526/Final/Documents/Quality%20Product%20Documents/handleiding_a4_portable_printer_300dpi.pdf).

## Licence

Code under the [MIT licence](LICENSE). The Fichero name and logo belong to Karsten International: they refer to the printer here and are not covered by this licence.
