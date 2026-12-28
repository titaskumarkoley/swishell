# Contributing

Thank you for helping. Small fixes can go straight into a pull request. For something larger, open an issue first, so that nobody works for nothing. Swishell is made and maintained by [Titas Kumar Koley](https://github.com/titaskumarkoley).

## Build

You need Windows (x64), the current stable [Rust](https://rustup.rs) and the Visual Studio Build Tools with "Desktop development with C++", which bring the Windows SDK.

```powershell
cargo test
```

```powershell
powershell -ExecutionPolicy Bypass -File tools/package.ps1
```

The second command builds the release and puts a program that is ready to run into `dist`. `cargo run` alone starts a plain terminal without completion, because the files beside the program are missing.

## Where things are

| File | What it does |
| --- | --- |
| `src/app.rs` | The window's content: tabs, keys, mouse, dialogs |
| `src/action.rs` | Table of all actions with their shortcuts, and the command palette |
| `src/features.rs` | What the actions do: panes, saved commands, files of servers |
| `src/settings.rs` | The settings page |
| `src/view.rs`, `src/paint.rs` | Drawing |
| `src/theme.rs` | Themes |
| `src/session.rs`, `src/scan.rs`, `src/block.rs` | Output of shells and its blocks |
| `src/complete.rs` | The `Tab` menu |
| `src/ssh.rs` | Servers, passwords, files |
| `src/safety.rs` | Destructive commands and secrets |
| `src/store.rs` | Files in the `.swishell` folder |
| `src/install.rs` | `--install` and `--uninstall` |
| `src/window.rs` | Messages from Windows |
| `shell/` | Scripts that make shells report their commands |
| `tools/` | Completion data, notices, release |

## Rules

- No new dependency for something that a few lines can do. Swishell starts fast because it is small.
- Nothing may use the internet unless the user has started it.
- Output of programs and answers of servers are not trusted.
- A change of logic comes with a test that fails without it.
- Comments say why, in full sentences.
- A new action goes into the table in `src/action.rs` and into `docs/shortcuts.md`. A test compares them.
- After a change of the packages, run `node tools/notices.mjs`.

## Completion data

`assets/commands.txt` is made by `tools/pack-commands.mjs`. Its first lines say how to run it. To add or correct a command, change `tools/extra-commands.mjs`: it wins over the collection.

## License

Your contribution is under the [MIT License](LICENSE), like the rest.
