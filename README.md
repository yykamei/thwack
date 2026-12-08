# thwack

<a href="https://github.com/yykamei/thwack/actions/workflows/ci.yml"><img alt="GitHub Actions workflow status" src="https://github.com/yykamei/thwack/actions/workflows/ci.yml/badge.svg"></a>
<a href="https://crates.io/crates/thwack"><img alt="Crates.io" src="https://img.shields.io/crates/v/thwack"></a>

thwack is a Command-line utility similar to ["Go to file" on GitHub](https://docs.github.com/en/github/searching-for-information-on-github/searching-on-github/finding-files-on-github).
You can search for a file in a directory and invoke an arbitrary command on it.

<img width="480" src="https://user-images.githubusercontent.com/13130705/160029304-f376fcd2-ad9e-4c1b-90b7-f7436d7bce0b.gif" alt="thwack on iTerm2">

## Why is this useful?

In many cases, we know the name of a file when we want to open it, but we may not be sure where it's located.
In this case, we can search it with our file explorer.
However, if we're in a terminal console, it's cumbersome to switch to another application.
There might be few command-line tools to support this functionality,
but they require us to combine some commands with pipes to get things done.

thwack is the solution! You can find and open a file quickly with it 🚀

## Installation

Install the prebuilt binary with Homebrew (macOS and Linux):

```console
brew trust yykamei/tap
brew install yykamei/tap/thwack
```

Homebrew 7 and later require the `brew trust` step before loading a
third-party formula.

If you have a Rust environment set up, you can use the `cargo install` command:

```console
cargo install thwack
```

## Getting Started

Just run this command and type the name of the file you'd like to find.
By hitting the Enter key on the file you wanted in the list of the results, you can execute an arbitrary command on it.

```console
thwack
```

Run `thwack --help` for more options.

## Scripting and AI agents

When `stdout` is not a TTY, thwack prints the ranked matches instead of opening the TUI. Pass `--print` to force this mode in a terminal:

```console
$ thwack --print --limit 5 error
src/error.rs
...
```

`--absolute` prints absolute paths, and `--all` removes the default limit of 20. Relative paths are relative to the starting point (`--starting-point`, default `.`).
Control characters in a path are escaped so that each match stays on one line; use `-0` for NUL-separated paths without escaping. Only UTF-8 paths are listed.
A run exits with 0 when at least one path matches, 1 when nothing matches, and 2 on an error.

Use `--json` for one JSON object per match, or `-0`/`--null` for NUL-separated raw paths:

```console
$ thwack --print --json error
{"relative":"src/error.rs","absolute":"/repo/src/error.rs","level":"exact","distance":4,"depth":1,"positions":[4,5,6,7,8]}
```

`positions` are byte offsets into `relative`. `--json` and `-0` are mutually exclusive. `--json` always includes both `relative` and `absolute`; filter the absolute path if it is sensitive. `-0` writes raw bytes and is intended for a pipe, not a terminal.

## Shortcuts

| Action                          | Shortcuts         |
| ------------------------------- | ----------------- |
| Move selection up               | `Ctrl+p` or `⬆️`  |
| Move selection down             | `Ctrl+n` or `⬇️`  |
| Execute command with selection  | `Enter`           |
| Copy relative path of selection | `Ctrl+d`          |
| Copy absolute path of selection | `Ctrl+y`          |
| Exit                            | `Esc` or `Ctrl+c` |

## Contributing

Thank you for considering contributing!

This project is so immature that you may wonder how to contribute.
Currently, all actions are welcome!
Open issues if you want to comment or ask something.
Open pull requests directly if you have any ideas.
There are many chances to improve this project, so don't hesitate to do something here 😄

Take a look at the [CONTRIBUTING.md](https://github.com/yykamei/thwack/blob/main/CONTRIBUTING.md), too.

## License

Copyright © 2021, Yutaka Kamei.

thwack is available under the terms of either the Apache License 2.0 or the MIT License, at your option.

See [LICENSE-APACHE](https://github.com/yykamei/thwack/blob/main/LICENSE-APACHE), [LICENSE-MIT](https://github.com/yykamei/thwack/blob/main/LICENSE-MIT) for details.
