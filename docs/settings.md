# Settings

Open the settings with the gear at the top right, or with `Ctrl+,`. Type to search in all pages. Every change counts at once.

![The settings page](images/settings.png)

The same settings are in `.swishell\settings.json` in your home folder. If you change the file, Swishell reads it again when you come back to its window. Values that make no sense are named at the bottom and replaced by the standard.

| Name | Standard | Meaning |
| --- | --- | --- |
| `theme` | `"Swishell Black"` | Name of the theme |
| `light_theme` | `"Swishell Light"` | Theme while Windows is light |
| `follow_windows` | `false` | Change between the two with Windows |
| `accent` | `""` | Own accent colour, `"#RRGGBB"` |
| `font` | `"Hack"` | Any installed font. Fixed-width fonts look right. |
| `font_size` | `14` | 6 to 48 |
| `line_height` | `1.0` | 0.8 to 2 |
| `cursor` | `"beam"` | `beam`, `block` or `underline` |
| `opacity` | `100` | 40 to 100 percent |
| `readable` | `true` | Lift colours that are hard to read |
| `compact` | `false` | Less space around blocks |
| `shell` | `"powershell"` | `powershell`, `pwsh`, `git-bash`, `cmd`, `wsl:<name>`, or the name of an own shell |
| `shells` | `[]` | Own shells: `{"name": "...", "command": "..."}` |
| `start_folder` | `""` | Folder of the first tab. Empty: your home folder |
| `restore` | `false` | Open the last tabs again |
| `hotkey` | `""` | Keys that show and hide Swishell from anywhere, such as `"Ctrl+Alt+Space"` |
| `copy_on_select` | `false` | Copy as soon as text is selected |
| `right_click` | `"menu"` | `menu` or `paste` |
| `warn_paste` | `true` | Ask before pasting several lines into a program that runs each at once |
| `confirm_close` | `true` | Ask before closing a running program |
| `kept_lines` | `100000` | Lines kept for each command |
| `editor` | `""` | Command that opens files. Empty: VS Code or Notepad |
| `remote_blocks` | `"ask"` | Blocks after a typed `ssh`: `ask` or `always` |
| `reconnect` | `true` | Connect again after a lost connection |
| `guard` | `"important"` | Question before destructive commands: `important`, `servers`, `everywhere` or `never` |
| `notify_agent` | `true` | Notifications from programs |
| `notify_long` | `true` | Notifications for long commands |
| `long_after` | `30` | Seconds after which a command counts as long |
| `assistant` | `""` | Command of your AI assistant. Empty: off |
| `save_history` | `true` | Keep commands for the next start |
| `hide_secrets` | `false` | Dots in place of secrets on the screen |
| `keys` | `{}` | Own shortcuts, for example `{"new_tab": "Ctrl+N"}`. The names are in [shortcuts.md](shortcuts.md). |

## Saved commands

They are in `commands.json` in the same folder. Words in braces are blanks: `kubectl logs {pod} -n {space}`. When you use the command, the first blank is selected, and `Tab` goes to the next.

## Another folder

Set the environment variable `SWISHELL_HOME` to keep everything somewhere else.
