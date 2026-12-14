use std::fmt::{self, Display};
use std::io::IsTerminal;
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorMode {
    Auto,
    Always,
    Never,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorStream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorPolicyInput<'a> {
    pub mode: ColorMode,
    pub no_color: bool,
    pub force_color: Option<&'a str>,
    pub stdout_is_terminal: bool,
    pub stderr_is_terminal: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ColorSpec {
    Standard(Color),
    Palette(u8),
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    fg: Option<ColorSpec>,
    bg: Option<ColorSpec>,
    bold: bool,
    dim: bool,
    italic: bool,
    underline: bool,
    blink: bool,
    reverse: bool,
    hidden: bool,
    strikethrough: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct Styled<'a> {
    style: Style,
    input: &'a str,
}

static COLOR_MODE: AtomicU8 = AtomicU8::new(0);

impl Color {
    pub fn paint(self, input: impl AsRef<str>) -> String {
        self.style().paint(input)
    }

    pub fn paint_to(self, input: impl AsRef<str>, out: &mut String) {
        self.style().paint_to(input, out);
    }

    pub fn style(self) -> Style {
        Style::new().fg(self)
    }

    pub fn on(self, bg: Color) -> Style {
        self.style().on(bg)
    }

    pub fn on_color(self, bg: Color) -> Style {
        self.style().on_color(bg)
    }

    pub fn bold(self) -> Style {
        self.style().bold()
    }

    pub fn underline(self) -> Style {
        self.style().underline()
    }

    pub fn dim(self) -> Style {
        self.style().dim()
    }

    pub fn italic(self) -> Style {
        self.style().italic()
    }

    pub fn blink(self) -> Style {
        self.style().blink()
    }

    pub fn reverse(self) -> Style {
        self.style().reverse()
    }

    pub fn hidden(self) -> Style {
        self.style().hidden()
    }

    pub fn strikethrough(self) -> Style {
        self.style().strikethrough()
    }

    pub fn on_256(self, index: u8) -> Style {
        self.style().on_256(index)
    }

    pub fn on_rgb(self, r: u8, g: u8, b: u8) -> Style {
        self.style().on_rgb(r, g, b)
    }

    pub fn fg_256(self, index: u8) -> Style {
        self.style().fg_256(index)
    }

    pub fn fg_rgb(self, r: u8, g: u8, b: u8) -> Style {
        self.style().fg_rgb(r, g, b)
    }

    fn fg_code(self) -> u8 {
        match self {
            Color::Black => 30,
            Color::Red => 31,
            Color::Green => 32,
            Color::Yellow => 33,
            Color::Blue => 34,
            Color::Magenta => 35,
            Color::Cyan => 36,
            Color::White => 37,
        }
    }

    fn bg_code(self) -> u8 {
        self.fg_code() + 10
    }
}

impl ColorSpec {
    fn write_fg_codes(self, codes: &mut Vec<String>) {
        match self {
            ColorSpec::Standard(color) => codes.push(color.fg_code().to_string()),
            ColorSpec::Palette(index) => {
                codes.push("38".to_string());
                codes.push("5".to_string());
                codes.push(index.to_string());
            }
            ColorSpec::Rgb(r, g, b) => {
                codes.push("38".to_string());
                codes.push("2".to_string());
                codes.push(r.to_string());
                codes.push(g.to_string());
                codes.push(b.to_string());
            }
        }
    }

    fn write_bg_codes(self, codes: &mut Vec<String>) {
        match self {
            ColorSpec::Standard(color) => codes.push(color.bg_code().to_string()),
            ColorSpec::Palette(index) => {
                codes.push("48".to_string());
                codes.push("5".to_string());
                codes.push(index.to_string());
            }
            ColorSpec::Rgb(r, g, b) => {
                codes.push("48".to_string());
                codes.push("2".to_string());
                codes.push(r.to_string());
                codes.push(g.to_string());
                codes.push(b.to_string());
            }
        }
    }
}

impl ColorMode {
    fn from_u8(value: u8) -> Self {
        match value {
            1 => ColorMode::Always,
            2 => ColorMode::Never,
            _ => ColorMode::Auto,
        }
    }

    fn as_u8(self) -> u8 {
        match self {
            ColorMode::Auto => 0,
            ColorMode::Always => 1,
            ColorMode::Never => 2,
        }
    }
}

pub fn set_color_mode(mode: ColorMode) {
    COLOR_MODE.store(mode.as_u8(), Ordering::Relaxed);
}

pub fn color_mode() -> ColorMode {
    ColorMode::from_u8(COLOR_MODE.load(Ordering::Relaxed))
}

pub fn should_color() -> bool {
    should_color_for(ColorStream::Stdout)
}

pub fn should_color_for(stream: ColorStream) -> bool {
    let force_color = std::env::var("FORCE_COLOR").ok();
    let input = ColorPolicyInput {
        mode: color_mode(),
        no_color: std::env::var_os("NO_COLOR").is_some(),
        force_color: force_color.as_deref(),
        stdout_is_terminal: std::io::stdout().is_terminal(),
        stderr_is_terminal: std::io::stderr().is_terminal(),
    };
    should_color_for_with_policy(stream, input)
}

pub fn should_color_for_with_policy(stream: ColorStream, input: ColorPolicyInput<'_>) -> bool {
    if let Some(value) = input.force_color {
        let trimmed = value.trim();
        if !trimmed.is_empty() && trimmed != "0" {
            return true;
        }
    }

    if input.no_color {
        return false;
    }

    match input.mode {
        ColorMode::Always => true,
        ColorMode::Never => false,
        ColorMode::Auto => match stream {
            ColorStream::Stdout => input.stdout_is_terminal,
            ColorStream::Stderr => input.stderr_is_terminal,
        },
    }
}

pub fn strip_ansi(input: impl AsRef<str>) -> String {
    let text = input.as_ref();
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == 0x1b {
            if i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                i += 2;
                while i < bytes.len() {
                    let b = bytes[i];
                    i += 1;
                    if (0x40..=0x7e).contains(&b) {
                        break;
                    }
                }
                continue;
            }

            if i + 1 < bytes.len() && bytes[i + 1] == b']' {
                i += 2;
                while i < bytes.len() {
                    let b = bytes[i];
                    if b == 0x07 {
                        i += 1;
                        break;
                    }
                    if b == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }

            i += 1;
            continue;
        }

        if let Some(ch) = text[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

pub fn visible_length(input: impl AsRef<str>) -> usize {
    let text = input.as_ref();
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == 0x1b {
            if i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                i += 2;
                while i < bytes.len() {
                    let b = bytes[i];
                    i += 1;
                    if (0x40..=0x7e).contains(&b) {
                        break;
                    }
                }
                continue;
            }

            if i + 1 < bytes.len() && bytes[i + 1] == b']' {
                i += 2;
                while i < bytes.len() {
                    let b = bytes[i];
                    if b == 0x07 {
                        i += 1;
                        break;
                    }
                    if b == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                        i += 2;
                        break;
                    }
                    i += 1;
                }
                continue;
            }

            i += 1;
            continue;
        }

        if let Some(ch) = text[i..].chars().next() {
            count += 1;
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    count
}

fn sgr_is_reset(params: &str) -> bool {
    let trimmed = params.trim();
    if trimmed.is_empty() {
        return true;
    }

    trimmed
        .split(';')
        .all(|part| part.trim().is_empty() || part.trim() == "0")
}

fn write_nested_safe(input: &str, open: &str, out: &mut String) {
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'[' {
            let mut j = i + 2;
            while j < bytes.len() {
                let b = bytes[j];
                j += 1;
                if (0x40..=0x7e).contains(&b) {
                    break;
                }
            }

            if j <= bytes.len() {
                out.push_str(&input[i..j]);
                let final_byte = bytes[j - 1];
                if final_byte == b'm' {
                    let params = &input[i + 2..j - 1];
                    if sgr_is_reset(params) {
                        out.push_str(open);
                    }
                }
                i = j;
                continue;
            }
        }

        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
}

impl Style {
    pub fn new() -> Self {
        Self {
            fg: None,
            bg: None,
            bold: false,
            dim: false,
            italic: false,
            underline: false,
            blink: false,
            reverse: false,
            hidden: false,
            strikethrough: false,
        }
    }

    pub fn fg(mut self, fg: Color) -> Self {
        self.fg = Some(ColorSpec::Standard(fg));
        self
    }

    pub fn fg_color(self, fg: Color) -> Self {
        self.fg(fg)
    }

    pub fn on(mut self, bg: Color) -> Self {
        self.bg = Some(ColorSpec::Standard(bg));
        self
    }

    pub fn bg(self, bg: Color) -> Self {
        self.on(bg)
    }

    pub fn on_color(self, bg: Color) -> Self {
        self.on(bg)
    }

    pub fn fg_256(mut self, index: u8) -> Self {
        self.fg = Some(ColorSpec::Palette(index));
        self
    }

    pub fn on_256(mut self, index: u8) -> Self {
        self.bg = Some(ColorSpec::Palette(index));
        self
    }

    pub fn fg_rgb(mut self, r: u8, g: u8, b: u8) -> Self {
        self.fg = Some(ColorSpec::Rgb(r, g, b));
        self
    }

    pub fn on_rgb(mut self, r: u8, g: u8, b: u8) -> Self {
        self.bg = Some(ColorSpec::Rgb(r, g, b));
        self
    }

    pub fn bold(mut self) -> Self {
        self.bold = true;
        self
    }

    pub fn dim(mut self) -> Self {
        self.dim = true;
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn underline(mut self) -> Self {
        self.underline = true;
        self
    }

    pub fn blink(mut self) -> Self {
        self.blink = true;
        self
    }

    pub fn reverse(mut self) -> Self {
        self.reverse = true;
        self
    }

    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }

    pub fn strikethrough(mut self) -> Self {
        self.strikethrough = true;
        self
    }

    pub fn when<F>(self, condition: bool, apply: F) -> Self
    where
        F: FnOnce(Self) -> Self,
    {
        if condition {
            apply(self)
        } else {
            self
        }
    }

    pub fn render<'a>(self, input: &'a str) -> Styled<'a> {
        Styled { style: self, input }
    }

    pub fn paint_to(self, input: impl AsRef<str>, out: &mut String) {
        let rendered = self.render(input.as_ref());
        rendered.write_to(out);
    }

    fn open_sequence(self) -> Option<String> {
        let mut codes = Vec::new();

        if let Some(fg) = self.fg {
            fg.write_fg_codes(&mut codes);
        }

        if self.bold {
            codes.push("1".to_string());
        }
        if self.dim {
            codes.push("2".to_string());
        }
        if self.italic {
            codes.push("3".to_string());
        }
        if self.underline {
            codes.push("4".to_string());
        }
        if self.blink {
            codes.push("5".to_string());
        }
        if self.reverse {
            codes.push("7".to_string());
        }
        if self.hidden {
            codes.push("8".to_string());
        }
        if self.strikethrough {
            codes.push("9".to_string());
        }

        if let Some(bg) = self.bg {
            bg.write_bg_codes(&mut codes);
        }

        if codes.is_empty() {
            None
        } else {
            Some(format!("\u{1b}[{}m", codes.join(";")))
        }
    }

    pub fn paint(self, input: impl AsRef<str>) -> String {
        self.render(input.as_ref()).to_string()
    }
}

impl Default for Style {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Styled<'a> {
    fn write_to(self, out: &mut String) {
        if !should_color() {
            out.push_str(self.input);
            return;
        }

        let Some(open) = self.style.open_sequence() else {
            out.push_str(self.input);
            return;
        };

        out.push_str(&open);
        write_nested_safe(self.input, &open, out);
        out.push_str("\u{1b}[0m");
    }
}

impl Display for Styled<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !should_color() {
            return f.write_str(self.input);
        }

        let Some(open) = self.style.open_sequence() else {
            return f.write_str(self.input);
        };

        let mut buf = String::with_capacity(self.input.len() + open.len() + 4);
        buf.push_str(&open);
        write_nested_safe(self.input, &open, &mut buf);
        buf.push_str("\u{1b}[0m");
        f.write_str(&buf)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        should_color_for_with_policy, Color, ColorMode, ColorPolicyInput, ColorStream, Style,
    };

    #[test]
    fn blue_paint_wraps_text_with_ansi_codes() {
        super::set_color_mode(ColorMode::Always);
        let colored = Color::Blue.paint("hello");
        assert_eq!(colored, "\u{1b}[34mhello\u{1b}[0m");
    }

    #[test]
    fn paint_with_background_color() {
        super::set_color_mode(ColorMode::Always);
        let colored = Color::Yellow.on(Color::Blue).paint("hi");
        assert_eq!(colored, "\u{1b}[33;44mhi\u{1b}[0m");
    }

    #[test]
    fn paint_with_multiple_styles() {
        super::set_color_mode(ColorMode::Always);
        let colored = Color::Cyan.bold().underline().on(Color::Black).paint("x");
        assert_eq!(colored, "\u{1b}[36;1;4;40mx\u{1b}[0m");
    }

    #[test]
    fn paint_with_256_foreground_and_background() {
        super::set_color_mode(ColorMode::Always);
        let colored = Color::Blue.fg_256(214).on_256(236).paint("idx");
        assert_eq!(colored, "\u{1b}[38;5;214;48;5;236midx\u{1b}[0m");
    }

    #[test]
    fn paint_with_rgb_foreground_and_background() {
        super::set_color_mode(ColorMode::Always);
        let colored = Color::Blue
            .fg_rgb(120, 45, 200)
            .on_rgb(5, 6, 7)
            .paint("rgb");
        assert_eq!(colored, "\u{1b}[38;2;120;45;200;48;2;5;6;7mrgb\u{1b}[0m");
    }

    #[test]
    fn color_can_set_rgb_background_directly() {
        super::set_color_mode(ColorMode::Always);
        let colored = Color::Yellow.on_rgb(1, 2, 3).paint("bg");
        assert_eq!(colored, "\u{1b}[33;48;2;1;2;3mbg\u{1b}[0m");
    }

    #[test]
    fn no_color_mode_returns_plain_text() {
        super::set_color_mode(ColorMode::Never);
        let colored = Color::Blue.bold().paint("plain");
        assert_eq!(colored, "plain");
    }

    #[test]
    fn should_color_respects_force_color() {
        let input = ColorPolicyInput {
            mode: ColorMode::Never,
            no_color: true,
            force_color: Some("1"),
            stdout_is_terminal: false,
            stderr_is_terminal: false,
        };
        assert!(should_color_for_with_policy(ColorStream::Stdout, input));
    }

    #[test]
    fn should_color_respects_no_color_when_not_forced() {
        let input = ColorPolicyInput {
            mode: ColorMode::Always,
            no_color: true,
            force_color: Some("0"),
            stdout_is_terminal: true,
            stderr_is_terminal: true,
        };
        assert!(!should_color_for_with_policy(ColorStream::Stdout, input));
    }

    #[test]
    fn should_color_auto_depends_on_stream_terminal() {
        let input = ColorPolicyInput {
            mode: ColorMode::Auto,
            no_color: false,
            force_color: None,
            stdout_is_terminal: false,
            stderr_is_terminal: true,
        };
        assert!(!should_color_for_with_policy(ColorStream::Stdout, input));
        assert!(should_color_for_with_policy(ColorStream::Stderr, input));
    }

    #[test]
    fn strip_ansi_removes_color_sequences() {
        let plain = super::strip_ansi("\u{1b}[31mred\u{1b}[0m");
        assert_eq!(plain, "red");
    }

    #[test]
    fn strip_ansi_removes_osc_sequences() {
        let with_osc = "\u{1b}]0;title\u{7}hello";
        let plain = super::strip_ansi(with_osc);
        assert_eq!(plain, "hello");
    }

    #[test]
    fn visible_length_ignores_ansi_sequences() {
        let styled = "\u{1b}[36;1mblue\u{1b}[0m";
        assert_eq!(super::visible_length(styled), 4);
    }

    #[test]
    fn supports_additional_text_effects() {
        super::set_color_mode(ColorMode::Always);
        let colored = Color::Green
            .dim()
            .italic()
            .blink()
            .reverse()
            .hidden()
            .strikethrough()
            .paint("fx");
        assert_eq!(colored, "\u{1b}[32;2;3;5;7;8;9mfx\u{1b}[0m");
    }

    #[test]
    fn when_conditionally_applies_style() {
        super::set_color_mode(ColorMode::Always);
        let enabled = Color::Blue.style().when(true, |s| s.bold()).paint("x");
        let disabled = Color::Blue.style().when(false, |s| s.bold()).paint("x");
        assert_eq!(enabled, "\u{1b}[34;1mx\u{1b}[0m");
        assert_eq!(disabled, "\u{1b}[34mx\u{1b}[0m");
    }

    #[test]
    fn paint_is_nested_safe_when_input_contains_reset() {
        super::set_color_mode(ColorMode::Always);
        let inner = Color::Blue.paint("in");
        let outer = Color::Red.paint(format!("L{}R", inner));
        assert_eq!(
            outer,
            "\u{1b}[31mL\u{1b}[34min\u{1b}[0m\u{1b}[31mR\u{1b}[0m"
        );
    }

    #[test]
    fn paint_is_nested_safe_for_empty_reset_sequence() {
        super::set_color_mode(ColorMode::Always);
        let outer = Color::Red.paint(format!("A{}B", "\u{1b}[m"));
        assert_eq!(outer, "\u{1b}[31mA\u{1b}[m\u{1b}[31mB\u{1b}[0m");
    }

    #[test]
    fn paint_to_appends_to_buffer() {
        super::set_color_mode(ColorMode::Always);
        let mut out = String::from("prefix:");
        Color::Yellow.bold().paint_to("ok", &mut out);
        assert_eq!(out, "prefix:\u{1b}[33;1mok\u{1b}[0m");
    }

    #[test]
    fn style_new_default_and_optional_fg_work() {
        super::set_color_mode(ColorMode::Always);
        let plain = Style::new().paint("p");
        let default_plain = Style::default().paint("q");
        let fx_only = Style::new().bold().paint("b");
        assert_eq!(plain, "p");
        assert_eq!(default_plain, "q");
        assert_eq!(fx_only, "\u{1b}[1mb\u{1b}[0m");
    }

    #[test]
    fn compatibility_alias_methods_work() {
        super::set_color_mode(ColorMode::Always);
        let alias = Style::new()
            .fg_color(Color::Cyan)
            .bg(Color::Black)
            .paint("x");
        let color_alias = Color::Yellow.on_color(Color::Blue).paint("y");
        assert_eq!(alias, "\u{1b}[36;40mx\u{1b}[0m");
        assert_eq!(color_alias, "\u{1b}[33;44my\u{1b}[0m");
    }

    #[test]
    fn lazy_render_path_matches_paint_output() {
        super::set_color_mode(ColorMode::Always);
        let style = Color::Magenta.bold();
        let eager = style.paint("z");
        let lazy = style.render("z").to_string();
        assert_eq!(eager, lazy);
    }
}
