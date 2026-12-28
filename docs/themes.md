# Themes

Choose a theme under Settings, Appearance. A click uses it at once. The command palette (`Ctrl+Shift+P`) finds themes by name too.

![Themes on the settings page](images/themes.png)

With "Follow Windows", Swishell uses a second, light theme while Windows is set to light apps.

## Make your own

Press "New theme" on the same page. Swishell writes an example into `.swishell\themes` in your home folder and opens it in your editor. Save it, come back and press "Read again".

```json
{
  "name": "My theme",
  "background": "#101418",
  "text": "#E0E6EC",
  "accent": "#18B0E8",
  "ansi": [
    "#5C6066", "#FF7B72", "#A5F06B", "#FFE28A", "#8CC8FF", "#F59BF0", "#7FE6E0", "#EDEDED",
    "#8A8F96", "#FFB0A8", "#CDFAA8", "#FFF0BC", "#BDE0FF", "#FFC0FB", "#B4F5F0", "#FFFFFF"
  ]
}
```

- `background`, `text` and `accent` are enough for the window. Lines, menus and quiet text are worked out from them, so that everything can be read.
- `ansi` holds the 16 colours of programs: black, red, green, yellow, blue, magenta, cyan, white, then the bright ones.
- `red`, `green`, `yellow` and `blue` are optional. They colour errors and the command you type.
- A theme with the name of a built-in one replaces it.

"Lift colours that are hard to read" corrects programs that print dark blue on black. It changes only colours with too little contrast.
