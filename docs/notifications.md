# Notifications and signs in tabs

Swishell shows what a program is doing: as a sign in its tab, in the taskbar, and as a Windows notification while you look at something else. Any program or script can use this. It prints a short sequence, and it works through SSH too.

In the examples, `ESC` is the character 27 and `BEL` the character 7.

## Send a notification

```
ESC ] 777 ; notify ; <title> ; <text> BEL
ESC ] 9 ; <text> BEL
```

In Bash:

```bash
printf '\033]777;notify;%s;%s\007' "Backup" "42 files copied"
```

In PowerShell:

```powershell
Write-Host "$([char]27)]777;notify;Backup;42 files copied$([char]7)" -NoNewline
```

## Say what is going on

Some texts have a meaning of their own. The title is then the name of the program.

| Text | Sign in the tab | Notification |
| --- | --- | --- |
| `Done` | green | "*title* is done" |
| `Needs your permission` | orange | "*title* needs your permission" |
| `Has a question` | orange | "*title* has a question" |
| `Waits for you` | orange | "*title* waits for you", only if you were not told yet |
| `Stopped with an error` | orange | "*title* stopped with an error" |

A command that ends while you are in another tab leaves a green sign, or a red one if it failed. `Ctrl+Shift+J` goes to the next tab that needs you.

Coding agents often have hooks: commands that run when something happens. Let the hook for "finished" print the sequence with `Done`, and the one for "asks for permission" the sequence with `Needs your permission`. If the agent catches the output of its hooks, look in its manual for the field that passes a sequence on to the terminal.

## Show progress

```
ESC ] 9 ; 4 ; <state> ; <percent> BEL
```

| State | Meaning |
| --- | --- |
| 0 | over |
| 1 | normal, with percent |
| 2 | failed |
| 3 | works, length unknown: a ring in the tab |
| 4 | paused |

## Limits

One tab can send a notification every two seconds. Under Settings, Notifications you can turn them off. Windows itself hides them while "Do not disturb" is on.
