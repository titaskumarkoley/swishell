# Microsoft ConPTY

`conpty.dll` and `OpenConsole.exe` are the console host that Microsoft publishes for other programs in the NuGet package `Microsoft.Windows.Console.ConPTY`. Both files are version 1.25.2611.09001, unchanged, and signed by Microsoft.

Swishell uses them in place of the console host of the installed Windows, because the newer one keeps the order of output and shell markers. Without these files Swishell still runs, as an ordinary terminal without blocks.

License: MIT, Copyright (c) Microsoft Corporation. The full text is in `THIRD-PARTY.md`.
