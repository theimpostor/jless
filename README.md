![jless logo and mascot](./logo/text-logo-with-mascot.svg)

This fork of [jless](https://github.com/PaulJuliusMartinez/jless) lets you
browse a directory and expand JSON and JSON Lines files in the same terminal
tree. You can also open a JSON or YAML file directly or pipe data into jless.

[![ci](https://github.com/theimpostor/jless/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/theimpostor/jless/actions/workflows/ci.yml)

## Browse a directory

```sh
jless .                # Start in the current directory
jless --mode line logs # Show JSON punctuation and closing brackets
```

Use `j` and `k` to move. Press `l`, Right, or Space on a directory or file to
open it in place. You can also click a row. Press `h` or Left to collapse it
or go to its parent. Press `q` to quit.

A directory is an object keyed by filename, with subdirectories first.
A `.json` file expands to its value. Each `.jsonl` or `.ndjson` file expands to
an array of records in order. Blank lines are skipped and a malformed record
shows its line number. Unreadable files show an error at their own key.
Other files and symlinks are listed without opening them.

Only the starting directory is listed at first. jless keeps loaded data in
memory, even when you collapse a row. Search (`/`), copy (`yy`), and
`:write` use this snapshot, including labels for unopened entries.
Use `e` to open the selected row and its siblings, or `E` to load the whole
subtree of each sibling. To search everything, press `g` then `E` before `/`.

Redirecting output loads the **entire tree**, including hidden entries, and
prints it as JSON. For example, `jless logs > snapshot.json` writes the
snapshot outside the input directory. Large trees can use substantial memory.

## Viewer features

- Clean syntax highlighted display of JSON data, omitting quotes around
  object keys, closing object and array delimiters, and trailing commas.
- Expand and collapse objects and arrays so you can see both the high-
  and low-level structure of the data.
- A wealth of vim-inspired movement commands for efficiently moving
  around and viewing data.
- Full regex-based search for finding exactly the data you're looking
  for.

This fork supports macOS and Linux.

## Installation

Build this fork with [Rust](https://rustup.rs/) 1.95 or newer.

```sh
cargo install --locked --git https://github.com/theimpostor/jless.git
```

From a local checkout, use `cargo run --locked -- <path>` to try it or
`cargo install --locked --path .` to install it.

### Docker

Build from the repository root with Docker BuildKit. The Ubuntu image runs
as UID and GID 1000 with `/data` as its working directory.

```sh
docker build -t theimpostor/jless:local .
docker run --rm -it --mount "type=bind,src=$PWD/examples,dst=/data,readonly" theimpostor/jless:local .
printf '%s\n' '{"ok":true}' | docker run --rm -i theimpostor/jless:local
```

Replace `$PWD/examples` with the absolute path you want to browse. Use
`-it` for the interactive viewer or `-i` alone for piped input and output.
For private files on Linux, add `--user "$(id -u):$(id -g)"` before the
image name to match your host account.

## Website

[jless.io](https://jless.io) is the official website for `jless`. Code
for the website is contained separately on the
[`website`](https://github.com/PaulJuliusMartinez/jless/tree/website) branch.

## Logo

The mascot of the `jless` project is Jules the jellyfish.

<img style="width: 250px;" alt="jless mascot" src="./logo/mascot.svg">

Art for Jules was created by
[`annatgraphics`](https://www.fiverr.com/annatgraphics).

## License

`jless` is released under the [MIT License](./LICENSE).
