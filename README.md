# Trainz Collection Manager

Shows the contents of a folder of Trainz addons and, later, installs them into
the game. It is at an early stage: reading addons works, through a command line
tool. There is no window yet.

## Build and run

1. Install Rust from <https://rustup.rs>.
2. Get 7-Zip from <https://7-zip.org>, which opens the archives. If it is
   installed on your computer, the app finds it. Otherwise make a folder `7-zip`
   in this project and put `7z.exe` and `7z.dll` in it (`7zz` on Linux and Mac).
3. Run one of these in the project folder:

```
cargo run --bin tcm-cli -- list <path>              show every addon in a file, folder or archive
cargo run --bin tcm-cli -- check <path>             read everything completely, write nothing
cargo run --bin tcm-cli -- unpack <path> <folder>   write every addon as an open folder
```

`cargo test` runs the tests. `cargo clippy` points out common mistakes, and
`cargo fmt` tidies up the layout of the code.

## Which file does what

| To change this | Open this |
|---|---|
| The text of an error message | `src/error.rs` |
| The commands of the command line tool | `src/bin/tcm-cli.rs` |
| Which files and folders are searched for addons | `src/read/mod.rs` |
| How `.cdp` files are read | `src/read/cdp.rs`, and `tags.rs` for the structure inside |
| How `config.txt` is made from a `.cdp` | `src/read/config_text.rs` |
| How open addon folders are read | `src/read/folder.rs` |
| How addons are found in archives | `src/read/archive.rs` |
| How 7-Zip is found and started | `src/read/seven_zip.rs` |
| How the settings in `config.txt` are read | `src/config.rs` |
| Which file names are refused as unsafe | `src/addon.rs` |
| How an addon is written to disk | `src/unpack.rs` |
| Letters such as "ö" in names | `src/text.rs` |
| The compression used in `.cdp` files | `src/decompress/` |

Everything starts at `for_each_addon` in `src/read/mod.rs`. It finds out what it
is looking at, lets one of the readers turn it into an `Addon`, and hands that
over. The code that receives it does not need to know where it came from.

## Licence

GPL-3.0, see `LICENSE`. 7-Zip is a separate program with its own licence.
