# color crate quick guide

This crate provides ANSI styling without external dependencies.

## Core usage

```rust
use color::Color;

let text = Color::Blue.paint("hello");
```

## Chained styles

```rust
use color::Color;

let text = Color::Yellow
.bold()
.underline()
.on(Color::Blue)
.paint("alert");
```

## Style-first alternative

```rust
use color::{Color, Style};

let text = Style::new()
.fg(Color::Blue)
.on(Color::Black)
.bold()
.paint("hello");

let same_default = Style::default().fg(Color::Blue).paint("hello");
```

## Extra effects

Available effects:

- `bold()`
- `dim()`
- `italic()`
- `underline()`
- `blink()`
- `reverse()`
- `hidden()`
- `strikethrough()`

Example:

```rust
use color::Color;

let text = Color::Green
.dim()
.italic()
.strikethrough()
.paint("demo");
```

## 256 color and RGB

```rust
use color::Color;

let idx = Color::Blue.fg_256(214).on_256(236).paint("idx");
let rgb = Color::Blue.fg_rgb(120, 45, 200).on_rgb(5, 6, 7).paint("rgb");
```

## Color policy

Use `ColorMode` with global setters:

```rust
use color::{set_color_mode, ColorMode};

set_color_mode(ColorMode::Auto);
```

Rules:

- `FORCE_COLOR` (non-empty and not `0`) forces color on
- `NO_COLOR` disables color when not forced
- `ColorMode::Auto` uses terminal detection

Stream-aware checks:

```rust
use color::{
should_color_for_with_policy, ColorMode, ColorPolicyInput, ColorStream,
};

let input = ColorPolicyInput {
mode: ColorMode::Auto,
no_color: false,
force_color: None,
stdout_is_terminal: false,
stderr_is_terminal: true,
};

assert!(!should_color_for_with_policy(ColorStream::Stdout, input));
assert!(should_color_for_with_policy(ColorStream::Stderr, input));
```

## Compatibility aliases

```rust
use color::{Color, Style};

let a = Style::new().fg_color(Color::Cyan).bg(Color::Black).paint("x");
let b = Color::Yellow.on_color(Color::Blue).paint("y");
```

## Utilities

### Strip ANSI escape sequences

```rust
use color::strip_ansi;

let plain = strip_ansi("\u{1b}[31mred\u{1b}[0m");
assert_eq!(plain, "red");
```

### Visible length

```rust
use color::visible_length;

let n = visible_length("\u{1b}[31mred
\u{1b}[0m");
assert_eq!(n, 3);
```

## Writing into an existing buffer

```rust
use color::Color;

let mut out = String::from("prefix:");
Color::Yellow.bold().paint_to("ok", &mut out);
```

## Conditional styling

```rust
use color::Color;

let debug = true;
let msg = Color::Blue.style().when(debug, |s| s.bold()).paint("line");
```

## Nested safety

If input contains reset codes, outer style is reapplied after each reset.
This helps preserve expected styling in composed output.

## Lazy rendering

`render` returns a displayable wrapper so formatting is deferred until output.

```rust
use color::Color;

let styled = Color::Magenta.bold().render("line");
let out = format!("{}", styled);
```
