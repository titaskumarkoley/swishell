# Privacy policy

Last changed: 28 December 2026

Swishell does not collect anything about you. There is no account, no usage statistics, no advertising and no crash reports that leave your PC.

## Connections to the internet

Swishell makes no connections by itself. It does not look for updates in the background.

Connections only happen when you start them:

- An SSH connection goes from your PC straight to the server you chose, through the SSH program of Windows.
- Commands that you run can use the internet. That is between you and these commands.
- Links and the button "Look for updates" open your browser.

The `Tab` menu runs a few harmless commands to find values, for example `git branch`, `docker ps` or, on a server, `kubectl get pods`. They ask the tools you already use, and nothing goes to Swishell's makers.

## What Swishell stores on your PC

Everything is in the folder `.swishell` in your home folder. You can read it, change it and delete it.

- `settings.json`: your settings
- `state.json`: size and place of the window, folders of the last tabs, and repositories in which you have used git
- `history.jsonl`: commands you ran on this PC, with their folder. You can turn this off or clear it. On the first start, Swishell takes over the history of PowerShell from your PC.
- `ssh.json`: names, addresses and users of your saved servers. No passwords.
- `commands.json`: your saved commands
- `themes`: your own themes
- `pasted`: pictures that you pasted from the clipboard, removed after 7 days
- `remote`: files of servers that you opened for editing, removed after 7 days
- `question.txt`: the last question for an assistant
- `crash.txt`: the place in the program where it stopped last. No content of your screen.

Swishell does not keep commands that seem to hold a password, or commands that start with a space.

## Passwords

A password of a server is only kept if you want it. It is then in the Windows Credential Manager, encrypted by Windows for your user. Swishell gives it only to the SSH program of Windows, and only for the user and address it belongs to.

## On servers

To show blocks, Swishell types one line into the shell of the server. This line lives only as long as the session. Swishell installs nothing there. The history of the server stays on the server: Swishell reads it for suggestions and does not write it to your PC.

## Assistants

If you set up a command line assistant, Swishell writes a failed command with the end of its output into a file and fills in a question. Nothing is sent until you press Enter. Secrets that Swishell recognizes are replaced by dots before that. What the assistant does with the text is covered by the privacy policy of its provider.

## Questions

Swishell is made by Titas Kumar Koley. Ask in the issues of the project, or write to titaskrkoley@gmail.com. Do not post private data in issues, because everyone can read them.
