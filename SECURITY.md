# Security

## Report a problem

Please do not open a public issue for a security problem. Use "Report a vulnerability" on the Security tab of this repository, or write to the developer, Titas Kumar Koley: titaskrkoley@gmail.com. Only the maintainers can read either.

Helpful details are the version (`swishell --version`), what an attacker could do, and the steps that show it. You will get an answer as soon as someone has looked at it. This is a volunteer project, so it can take a few days.

Only the latest release gets fixes.

## How Swishell protects you

- **Output of programs is not trusted.** Swishell reads its own markers only with a random code that each shell gets at its start. A file that you print, or a server, cannot fake a command block. Programs can put text on the clipboard but cannot read it.
- **Pasting.** Control characters are removed from pasted text. Several lines for a program that would run each one at once need a yes.
- **Passwords** are in the Windows Credential Manager. Swishell hands one out only to its own `ssh.exe`, and only for the exact user and address. A question that names someone else goes to you.
- **Unknown servers** always need a yes. If the key of a known server changes, Swishell does not connect.
- **Repositories.** Swishell runs `git status` by itself only where you have used git before, and turns off settings that could start other programs.
- **Pipes** between Swishell and its shells can only be opened by your own Windows user, once.
- **Links** open only if they start with `http://` or `https://`.

## What Swishell cannot do

A program that already runs with your rights can read what you can read. Swishell is no protection against that.

Releases are not signed at the moment. Each one comes with a SHA-256 checksum, and you can build Swishell yourself.
