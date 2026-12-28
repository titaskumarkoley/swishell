<p align="center"><img src="assets/swishell.png" width="112" alt=""></p>

<h1 align="center">Swishell</h1>

<p align="center">A fast terminal for Windows with command blocks, autocomplete and SSH.</p>

![The launch film of Swishell: a wall of text is cut into command blocks, a line completes itself, one command runs in four panes, a dangerous command on a server is stopped, and sixteen themes pass by](docs/media/launch.webp)

<p align="center">It has music: <a href="../../raw/main/docs/media/launch.mp4">get the film with sound</a>, 39 seconds. How it is made is in <a href="launch/README.md">launch</a>.</p>

Swishell is written in Rust and draws its window itself. No browser engine, no account, no data that leaves your PC.

## Download

1. Get `swishell-<version>-x64.zip` from the [latest release](../../releases/latest) and unpack it.
2. Run `swishell.exe`. It works from any folder.
3. To install it for your user, with an entry in the Start menu, run this in the unpacked folder. It needs no administrator rights.

```powershell
.\swishell.exe --install
```

To remove it, use "Installed apps" in Windows or `swishell --uninstall`.

> The releases are not signed yet, so Windows may say that it protected your PC. Compare the file with its SHA-256 checksum from the release page, then choose "More info" and "Run anyway". You can also [build Swishell yourself](CONTRIBUTING.md).

Swishell is made for Windows 11, x64. Windows 10 from version 1903 has what it needs, but is not tested yet.

## What it does

### Blocks

Each command and its output stand together, with folder, time and exit code. Copy the output, run it again, save it to a file, or copy it as Markdown for an issue. Failed commands are red.

![A failed test turns red, and its output is copied with one click](docs/media/blocks.webp)

### Autocomplete

`Tab` offers subcommands, options and files for more than 700 tools, and the values that count right now: branches, changed files, containers, npm scripts, and on servers also pods and pm2 programs.

![The Tab key completes a branch, then the options of docker run](docs/media/complete.webp)

### SSH

Save a server and open it with a click. Passwords are in the Windows Credential Manager. Blocks and autocomplete work on the server too, without installing anything there. Upload and download files, or edit a file of the server in your own editor. If the connection breaks, Swishell connects again and goes back to your folder. [More about servers](docs/ssh.md)

![A new SSH connection is saved and appears as a button](docs/media/ssh.webp)

### Panes and the command palette

`Ctrl+Shift+P` finds every action. Split a tab, and run one command in all panes at once.

![The palette splits the tab, and one command runs in both panes](docs/media/panes.webp)

### Settings and themes

A click on the gear at the top right opens the settings. 16 themes, light and dark, any fixed-width font, your own themes as small JSON files, and every shortcut can be changed.

![The settings page changes the theme, then finds a setting by name](docs/media/themes.webp)

### More at work

| | |
| --- | --- |
| **History.** While you type, your earlier commands suggest the rest. <br> ![A suggestion completes a command from the history](docs/media/history.webp) | **Saved commands.** They have blanks to fill in, such as `kubectl logs {pod}`. <br> ![A saved command with two blanks](docs/media/saved.webp) |
| **Safety.** Destructive commands need a yes, on the servers you mark or everywhere, and secrets on the screen turn into dots. <br> ![A question before a folder is deleted, then hidden secrets](docs/media/safety.webp) | **Tabs show progress.** They also say when something is done or needs you. <br> ![A build runs in another tab, which gets a green sign when it is done](docs/media/progress.webp) |

### Small things that save a bad day

- **Important servers** are red, and `rm -rf`, `kubectl delete` or `git push --force` need a yes there.
- **Secrets on the screen** turn into dots with `Ctrl+Shift+H`, before you share it.
- **Tabs show who needs you.** Long commands, builds and coding agents can report that they are done or have a question. `Ctrl+Shift+J` goes there. [How it works](docs/notifications.md)
- **Pasted pictures** become files, and their path goes into the command.
- **Pasting several lines** needs a yes where each line would run at once.
- **`src/main.rs:12`** in the output opens in your editor with Ctrl and a click.

## More

- [Settings](docs/settings.md)
- [Shortcuts](docs/shortcuts.md)
- [Servers](docs/ssh.md)
- [Themes](docs/themes.md)
- [Notifications](docs/notifications.md)
- [What is new](CHANGELOG.md)

## Privacy

Swishell has no telemetry and makes no connections by itself, not even to look for updates. The [privacy policy](PRIVACY.md) lists every file it writes.

## Help

Questions and problems are welcome in the [issues](../../issues). Please report security problems [in private](SECURITY.md). If you want to change something, read [CONTRIBUTING.md](CONTRIBUTING.md).

## Developer

Swishell is made by **Titas Kumar Koley**.

- Email: [titaskrkoley@gmail.com](mailto:titaskrkoley@gmail.com)
- GitHub: [titaskumarkoley](https://github.com/titaskumarkoley)

## License

[MIT](LICENSE), Copyright (c) 2026 Titas Kumar Koley. Swishell contains work of others, listed in the [third-party notices](THIRD-PARTY.md). Please also read the [terms of use](TERMS.md).
