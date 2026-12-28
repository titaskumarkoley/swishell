# Servers

## Save a connection

Press "Add SSH connection" in an empty tab or in the menu beside the plus sign. You can paste a whole `ssh` command into the field "Server", and Swishell takes it apart. "Test connection" signs in once and tells you what is wrong if it does not work.

A click on the connection opens it. The password is in the Windows Credential Manager. Without a saved password, Swishell asks each time.

"Import from ~/.ssh/config" under Settings, SSH takes over the servers of that file. The file stays as it is.

## Blocks on servers

On a saved connection, blocks and autocomplete turn on by themselves. After an `ssh` that you typed, Swishell offers it in a bar at the bottom, or does it at once if you choose "Always" in the settings.

The server needs Bash 4.4 or newer. Swishell types one line into the shell, and nothing stays on the server. With another shell, the tab is an ordinary terminal.

## Files

- **Upload:** the plus icon beside the folder, or `Ctrl+Shift+U`. The files go into the folder where you are. Swishell asks before it replaces something, and a file gets its real name only when it is complete.
- **Download:** "Download a file from the server" in the command palette. If you select a name in the output first, it is filled in.
- **Edit here:** "Edit a file of the server on this PC" opens the file in your editor. When you save it, Swishell uploads it. It asks the first time. Keep the tab open until you are done.

These use a second connection with the same sign-in, so they do not disturb a running program.

## Important servers

Click on the flag beside a server under Settings, SSH, or right-click the server in an empty tab. Its tab turns red, and commands such as `rm -rf`, `kubectl delete`, `git push --force` or `DROP TABLE` need a yes. You can also turn this question on for all servers or everywhere.

![Saved servers on the settings page, one with a red flag](images/ssh.png)

The check looks at the words of the command. It does not find what a script does.

## After a lost connection

Swishell connects again by itself, with growing pauses, and goes back to the folder where you were. It only does this when it can sign in without a question. Programs that ran on the server have ended with the connection. Use `tmux` or `screen` on the server for work that must go on.
