# Trainz Collection Manager

Shows a folder of Trainz addons with pictures, and installs them into TRS2004
with every part they need. Your addon files are only read, never changed.

- Reads `.cdp` files, open addon folders, and `.zip`, `.rar` and `.7z` archives,
  without unpacking them first
- Finds the wheels, cabs, sounds and other parts an item needs, also when a newer
  item has replaced them
- Removes items again, with the parts nothing else uses
- Works without a game too: it can save an item and its parts to a folder
- Runs on your own computer only. No account, and nothing is sent anywhere

It is an unofficial program, not connected to Auran or N3V Games.

## Build and run

1. Install Rust from <https://rustup.rs>. On Linux you also need the packages
   listed under "Linux" on <https://docs.slint.dev/latest/docs/slint/guide/platforms/desktop/>.
2. Get 7-Zip from <https://7-zip.org>, which opens the archives. If it is
   installed on your computer, the app finds it. Otherwise make a folder `7-zip`
   in this project and put `7z.exe` and `7z.dll` in it (`7zz` on Linux and Mac).
3. Run `cargo run --release` in the project folder.

`cargo test` runs the tests. `cargo clippy` points out common mistakes, and
`cargo fmt` tidies up the layout of the code. To give the app to somebody else on
Windows, run `powershell -ExecutionPolicy Bypass -File package.ps1`. It makes a zip
with everything in it.

There is a command line tool as well, for testing. This shows what it can do:

```
cargo run --bin tcm-cli
```

## Changing how it looks

The screens are in `ui`. They are plain text and need no knowledge of Rust. The
"Slint" extension for VS Code shows them live while you edit.

| To change this | Open this |
|---|---|
| Colours, text sizes, icons | `ui/look.slint` |
| Buttons, fields, drop-down lists | `ui/widgets.slint` |
| The bar at the top | `ui/header.slint` |
| The menu on the left | `ui/side.slint` |
| The selected item | `ui/details.slint` |
| The pictures and the list | `ui/items.slint` |
| The big picture | `ui/big-picture.slint` |
| Settings, Help, About and the other pages | `ui/pages/` |

## Changing what it does

| To change this | Open this |
|---|---|
| What happens after a click | `src/app/`, one file for each part of the window |
| The text of an error message | `src/error.rs` |
| Searching, sorting, grouping | `src/browse.rs` |
| The remarks about an item, such as "Repaired" | `src/collection.rs` |
| In which menu entry and type an item belongs, its country and period | `src/library/describe.rs` |
| Which picture an item gets | `src/library/pictures.rs` |
| What is kept in `library.db` | `src/library/database.rs` |
| How a collection is scanned | `src/library/scan.rs` |
| How needed parts are found | `src/parts.rs` |
| How missing parts are replaced | `src/repairs.rs` |
| Installing and removing | `src/install/` |
| Everything specific to TRS2004 | `src/games/trs2004.rs` |
| How `.cdp` files, folders and archives are read | `src/read/` |
| The compression used in `.cdp` files | `src/decompress/` |
| What is remembered on this computer | `src/settings.rs` |

`data/trs2004/built-in.txt` lists the items that come with the game.

## The _tcm-data folder

The app keeps everything about a collection in `_tcm-data` inside it, so the
collection can move to another drive or computer. You can add three things there
yourself:

| File | What it does |
|---|---|
| `pictures/1234_5.jpg` | Your own photo of an item, named after its Trainz id. `.webp` and `.png` work too. `1234_5_map.jpg` is the map of a route |
| `repairs.txt` | What to use for parts that cannot be found, one per line: `1234:5 \| hornsound \| <kuid:1234:6> \| <kuid:1234:7>` for the item, the setting, the missing part and the replacement |
| `tested.txt` | What works in the game, one per line: `1234:5 \| 0 \| works` for the item, its version and the result. `left out` hides an item |

After adding any of these, choose "Look for new files" in the app.

## Licence

GPL-3.0, see `LICENSE`. 7-Zip is a separate program with its own licence. The
icons are from Tabler, see `ui/icons/LICENCE.txt`.
