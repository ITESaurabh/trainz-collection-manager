# Notes for working on this project

`README.md` has the build steps and lists which file does what. `PLAN.md` and
`PLAN-3D.md` hold the original plan. They exist only on the owner's computer and
are not committed.

## Rules

- The owner is new to Rust and maintains this code. Small files with one job,
  plain names, no clever generics or macros. No code for things nobody asked for.
- Comments say why, not what. Match the tone of the file.
- Commit straight to `main` in small steps that each do one thing. No co-author
  or AI lines. Use the GitHub no-reply address, as in `git log`. Never push
  without being asked.
- Stage files by name. Leave everything that is already staged alone.
- Nothing from the owner's collection goes into the repo: no addon ids, names,
  pictures, paths or numbers about it. Use made-up examples.
- Never test on the owner's game or collection. Make a copy.
- If a virus scanner flags a build, stop and tell the owner. Do not work around it.

## Things the code cannot tell you

- `src/decompress/frequency_tree.rs` copies the game's own DLL step by step. The
  tests are not enough here: check a change by unpacking real addons before and
  after it.
- What `describe.rs` and `new_item.rs` find is stored in `library.db`. After
  changing them, raise `DATA_VERSION` in `database.rs`, or old libraries keep the
  old values.
- TRS2004 makes a new list of its items when `Cache\world_cache_dispatcher.chump`
  is gone. The app deletes only that file. `PLAN.md` also changes `caching.txt`,
  which turned out not to be needed.
- `data/trs2004/built-in.txt` comes from the caches of the game's own `.ja` files,
  and from its `Engines` folder. Do not add what is in somebody's downloads folder.
- Most people have only a collection, without `repairs.txt` or `tested.txt`. What
  the app says about an item has to come from the addon files.
- `repairs.txt` and `tested.txt` are read from `_tcm-data` in the collection. They
  are not in the repo, because they come from the owner's collection.
- Larger text works by telling the window it is on a screen with a higher scale,
  see `apply_text_size` in `src/app/pages.rs`.

## Slint

- A `Button` outside a layout fills its parent. Give it
  `width: self.preferred-width`.
- A component has to be above the place where it is used, and `@children` cannot
  be inside an `if`.

## Testing the window

- `cargo test` needs 7-Zip, see `README.md`.
- On Windows, set `APPDATA` to an empty folder to run the app with its own
  settings.
- To take pictures of it, make a small crate outside this repo that calls
  `tcm::app::start()`, sends clicks with `window.dispatch_event`, and saves
  `window.take_snapshot()`. Move the mouse over things as well: some parts only
  show on hover.
- Windows cannot replace a program that is running. If the owner has the app open,
  build with `--target-dir target/next`.

## Still open

- The 3D view, see `PLAN-3D.md`
- Linux and Mac: never built or tried
- Installing into Trainz 2012
- File dialogs and dragging files in with the mouse were not tested by hand
- Whether the Discord link in `src/app/pages.rs` is the right server
