use std::ffi::OsString;
use std::fmt;
use std::path::PathBuf;

#[cfg(windows)]
use std::{env, fs, path::Path};

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl Rgba {
    const fn new(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self {
            red,
            green,
            blue,
            alpha,
        }
    }

    pub const fn opaque(rgb: Rgb) -> Self {
        Self::new(rgb.red, rgb.green, rgb.blue, 255)
    }

    #[cfg(windows)]
    pub const fn rgb(self) -> Rgb {
        Rgb::new(self.red, self.green, self.blue)
    }
}

impl Rgb {
    const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }
}

impl<'de> Deserialize<'de> for Rgb {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct RgbVisitor;

        impl Visitor<'_> for RgbVisitor {
            type Value = Rgb;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a color in #RRGGBB format")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if value.len() != 7 || !value.starts_with('#') {
                    return Err(E::custom("color must use #RRGGBB format"));
                }
                let component = |range| {
                    u8::from_str_radix(&value[range], 16)
                        .map_err(|_| E::custom("color must use hexadecimal #RRGGBB format"))
                };
                Ok(Rgb::new(
                    component(1..3)?,
                    component(3..5)?,
                    component(5..7)?,
                ))
            }
        }

        deserializer.deserialize_str(RgbVisitor)
    }
}

impl<'de> Deserialize<'de> for Rgba {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct RgbaVisitor;

        impl Visitor<'_> for RgbaVisitor {
            type Value = Rgba;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a color in #RRGGBB or #RRGGBBAA format")
            }

            fn visit_str<E>(self, value: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if !value.starts_with('#') || (value.len() != 7 && value.len() != 9) {
                    return Err(E::custom("color must use #RRGGBB or #RRGGBBAA format"));
                }
                let component = |range| {
                    u8::from_str_radix(&value[range], 16).map_err(|_| {
                        E::custom("color must use hexadecimal #RRGGBB or #RRGGBBAA format")
                    })
                };
                Ok(Rgba::new(
                    component(1..3)?,
                    component(3..5)?,
                    component(5..7)?,
                    if value.len() == 9 {
                        component(7..9)?
                    } else {
                        255
                    },
                ))
            }
        }

        deserializer.deserialize_str(RgbaVisitor)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Colors {
    pub background: Rgba,
    pub foreground: Rgb,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Padding {
    pub left: u32,
    pub right: u32,
    pub top: u32,
    pub bottom: u32,
}

impl Padding {
    const fn new(left: u32, right: u32, top: u32, bottom: u32) -> Self {
        Self {
            left,
            right,
            top,
            bottom,
        }
    }

    const fn all(value: u32) -> Self {
        Self::new(value, value, value, value)
    }
}

impl<'de> Deserialize<'de> for Padding {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum PaddingValue {
            All(u32),
            Sides(PaddingSides),
        }

        #[derive(Default, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        struct PaddingSides {
            left: u32,
            right: u32,
            top: u32,
            bottom: u32,
        }

        Ok(match PaddingValue::deserialize(deserializer)? {
            PaddingValue::All(value) => Self::all(value),
            PaddingValue::Sides(sides) => {
                Self::new(sides.left, sides.right, sides.top, sides.bottom)
            }
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub background: Rgba,
    pub foreground: Rgb,
    pub border: Rgb,
    pub border_weight: u32,
    pub prompt: Colors,
    pub prompt_border: Rgb,
    pub prompt_padding: Padding,
    pub selected: Colors,
    pub non_selected: Colors,
    pub non_selected_secondary: Option<Colors>,
    pub candidate_padding: Padding,
    pub font: String,
    pub font_size: u32,
    pub window_width: u32,
    pub candidate_count: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            background: Rgba::opaque(Rgb::new(30, 30, 34)),
            foreground: Rgb::new(238, 238, 242),
            border: Rgb::new(70, 70, 78),
            border_weight: 1,
            prompt: Colors {
                background: Rgba::opaque(Rgb::new(42, 42, 48)),
                foreground: Rgb::new(238, 238, 242),
            },
            prompt_border: Rgb::new(82, 82, 92),
            prompt_padding: Padding::default(),
            selected: Colors {
                background: Rgba::opaque(Rgb::new(53, 61, 79)),
                foreground: Rgb::new(104, 151, 255),
            },
            non_selected: Colors {
                background: Rgba::opaque(Rgb::new(30, 30, 34)),
                foreground: Rgb::new(238, 238, 242),
            },
            non_selected_secondary: None,
            candidate_padding: Padding::default(),
            font: "Segoe UI".to_owned(),
            font_size: 19,
            window_width: 720,
            candidate_count: 10,
        }
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawConfig {
    background: Option<Rgba>,
    foreground: Option<Rgb>,
    border: Option<Rgb>,
    border_weight: Option<u32>,
    prompt: Option<RawPromptColors>,
    candidate: Option<RawCandidate>,
    selected: Option<RawColors>,
    non_selected: Option<RawNonSelectedColors>,
    font: Option<String>,
    font_size: Option<u32>,
    window_width: Option<u32>,
    candidate_count: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawColors {
    background: Option<Rgba>,
    foreground: Option<Rgb>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawPromptColors {
    background: Option<Rgba>,
    foreground: Option<Rgb>,
    border: Option<Rgb>,
    padding: Option<Padding>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawCandidate {
    padding: Option<Padding>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RawNonSelectedColors {
    background: Option<Rgba>,
    foreground: Option<Rgb>,
    secondary: Option<RawColors>,
}

impl Config {
    #[cfg(windows)]
    pub fn load_from_command_line() -> Result<(Self, String, char, bool, String, bool), String> {
        let Arguments {
            config_path,
            prompt,
            input_separator,
            escape_newlines,
            initial_text,
            reverse,
        } = parse_arguments(env::args_os().skip(1))?;
        let path_was_explicit = config_path.is_some();
        let path = config_path.or_else(default_config_path);

        let config = match path {
            Some(path) => match fs::read_to_string(&path) {
                Ok(json) => {
                    Self::from_json(&json).map_err(|error| format!("{}: {error}", path.display()))
                }
                Err(error)
                    if !path_was_explicit && error.kind() == std::io::ErrorKind::NotFound =>
                {
                    Ok(Self::default())
                }
                Err(error) => Err(format!("{}: {error}", path.display())),
            },
            None => Ok(Self::default()),
        }?;
        Ok((
            config,
            prompt,
            input_separator,
            escape_newlines,
            initial_text,
            reverse,
        ))
    }

    fn from_json(json: &str) -> Result<Self, String> {
        let raw: RawConfig = serde_json::from_str(json).map_err(|error| error.to_string())?;
        let mut config = Self::default();
        if let Some(background) = raw.background {
            config.background = background;
        }
        if let Some(foreground) = raw.foreground {
            config.foreground = foreground;
        }
        if let Some(border) = raw.border {
            config.border = border;
        }
        if let Some(border_weight) = raw.border_weight {
            config.border_weight = border_weight;
        }

        let prompt = raw.prompt.unwrap_or_default();
        merge_colors_with_global(
            &mut config.prompt,
            prompt.background,
            prompt.foreground,
            raw.background,
            raw.foreground,
        );
        if let Some(border) = prompt.border {
            config.prompt_border = border;
        }
        if let Some(padding) = prompt.padding {
            config.prompt_padding = padding;
        }

        let candidate_padding = raw.candidate.unwrap_or_default().padding;

        let selected = raw.selected.unwrap_or_default();
        merge_colors_with_global(
            &mut config.selected,
            selected.background,
            selected.foreground,
            raw.background,
            raw.foreground,
        );

        let non_selected = raw.non_selected.unwrap_or_default();
        merge_colors_with_global(
            &mut config.non_selected,
            non_selected.background,
            non_selected.foreground,
            raw.background,
            raw.foreground,
        );
        if let Some(secondary) = non_selected.secondary {
            let mut colors = config.non_selected;
            merge_colors(&mut colors, secondary.background, secondary.foreground);
            config.non_selected_secondary = Some(colors);
        }

        if let Some(font) = raw.font {
            config.font = font;
        }
        if let Some(font_size) = raw.font_size {
            config.font_size = font_size;
        }
        if let Some(padding) = candidate_padding {
            config.candidate_padding = padding;
        }
        if let Some(window_width) = raw.window_width {
            config.window_width = window_width;
        }
        if let Some(candidate_count) = raw.candidate_count {
            config.candidate_count = candidate_count;
        }
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> Result<(), String> {
        if self.font.trim().is_empty() {
            return Err("font must not be empty".to_owned());
        }
        if !(6..=96).contains(&self.font_size) {
            return Err("font_size must be between 6 and 96".to_owned());
        }
        if self.border_weight > 32 {
            return Err("border_weight must be between 0 and 32".to_owned());
        }
        if !(200..=16_384).contains(&self.window_width) {
            return Err("window_width must be between 200 and 16384".to_owned());
        }
        if !(1..=100).contains(&self.candidate_count) {
            return Err("candidate_count must be between 1 and 100".to_owned());
        }
        for (name, padding) in [
            ("prompt.padding", self.prompt_padding),
            ("candidate.padding", self.candidate_padding),
        ] {
            if [padding.left, padding.right, padding.top, padding.bottom]
                .into_iter()
                .any(|value| value > 4096)
            {
                return Err(format!("{name} values must be between 0 and 4096"));
            }
        }
        Ok(())
    }
}

fn merge_colors(colors: &mut Colors, background: Option<Rgba>, foreground: Option<Rgb>) {
    if let Some(background) = background {
        colors.background = background;
    }
    if let Some(foreground) = foreground {
        colors.foreground = foreground;
    }
}

fn merge_colors_with_global(
    colors: &mut Colors,
    background: Option<Rgba>,
    foreground: Option<Rgb>,
    global_background: Option<Rgba>,
    global_foreground: Option<Rgb>,
) {
    merge_colors(
        colors,
        background.or(global_background),
        foreground.or(global_foreground),
    );
}

#[derive(Debug, PartialEq, Eq)]
struct Arguments {
    config_path: Option<PathBuf>,
    prompt: String,
    input_separator: char,
    escape_newlines: bool,
    initial_text: String,
    reverse: bool,
}

fn parse_arguments(args: impl IntoIterator<Item = OsString>) -> Result<Arguments, String> {
    let mut args = args.into_iter();
    let mut config_path = None;
    let mut prompt = None;
    let mut input_separator = None;
    let mut escape_newlines = false;
    let mut initial_text = None;
    let mut reverse = false;
    while let Some(argument) = args.next() {
        if argument == "--reverse" {
            if reverse {
                return Err("--reverse may only be specified once".to_owned());
            }
            reverse = true;
        } else if argument == "--escape-newlines" {
            if escape_newlines {
                return Err("--escape-newlines may only be specified once".to_owned());
            }
            escape_newlines = true;
        } else if argument == "--config" || argument == "-c" {
            if config_path.is_some() {
                return Err("--config may only be specified once".to_owned());
            }
            config_path = Some(
                args.next()
                    .map(PathBuf::from)
                    .ok_or_else(|| "--config requires a file path".to_owned())?,
            );
        } else if let Some(value) = argument
            .to_str()
            .and_then(|arg| arg.strip_prefix("--config="))
        {
            if config_path.is_some() {
                return Err("--config may only be specified once".to_owned());
            }
            if value.is_empty() {
                return Err("--config requires a file path".to_owned());
            }
            config_path = Some(PathBuf::from(value));
        } else if argument == "--prompt" || argument == "-p" {
            if prompt.is_some() {
                return Err("--prompt may only be specified once".to_owned());
            }
            prompt = Some(
                args.next()
                    .ok_or_else(|| "--prompt requires text".to_owned())?
                    .to_string_lossy()
                    .into_owned(),
            );
        } else if let Some(value) = argument
            .to_str()
            .and_then(|arg| arg.strip_prefix("--prompt="))
        {
            if prompt.is_some() {
                return Err("--prompt may only be specified once".to_owned());
            }
            prompt = Some(value.to_owned());
        } else if argument == "--initial-text" {
            if initial_text.is_some() {
                return Err("--initial-text may only be specified once".to_owned());
            }
            initial_text = Some(
                args.next()
                    .ok_or_else(|| "--initial-text requires text".to_owned())?
                    .to_string_lossy()
                    .into_owned(),
            );
        } else if let Some(value) = argument
            .to_str()
            .and_then(|arg| arg.strip_prefix("--initial-text="))
        {
            if initial_text.is_some() {
                return Err("--initial-text may only be specified once".to_owned());
            }
            initial_text = Some(value.to_owned());
        } else if argument == "--input-separator" || argument == "--separator" || argument == "-s" {
            if input_separator.is_some() {
                return Err("--input-separator may only be specified once".to_owned());
            }
            let value = args
                .next()
                .ok_or_else(|| "--input-separator requires a character".to_owned())?;
            input_separator = Some(parse_separator(&value)?);
        } else if let Some(value) = argument.to_str().and_then(|arg| {
            arg.strip_prefix("--input-separator=")
                .or_else(|| arg.strip_prefix("--separator="))
        }) {
            if input_separator.is_some() {
                return Err("--input-separator may only be specified once".to_owned());
            }
            input_separator = Some(parse_separator(std::ffi::OsStr::new(value))?);
        } else {
            return Err(format!("unknown argument: {}", argument.to_string_lossy()));
        }
    }
    let input_separator = input_separator.unwrap_or('\n');
    if escape_newlines && input_separator != '\n' {
        return Err("--escape-newlines requires newline input separation".to_owned());
    }
    Ok(Arguments {
        config_path,
        prompt: prompt.unwrap_or_default(),
        input_separator,
        escape_newlines,
        initial_text: initial_text.unwrap_or_default(),
        reverse,
    })
}

fn parse_separator(value: &std::ffi::OsStr) -> Result<char, String> {
    let value = value
        .to_str()
        .ok_or_else(|| "--input-separator must be valid Unicode".to_owned())?;
    let mut characters = value.chars();
    let separator = characters
        .next()
        .ok_or_else(|| "--input-separator requires a character".to_owned())?;
    if characters.next().is_some() {
        return Err("--input-separator must be exactly one character".to_owned());
    }
    Ok(separator)
}

#[cfg(windows)]
fn default_config_path() -> Option<PathBuf> {
    let home = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME"))?;
    Some(Path::new(&home).join(".config").join("fwmenu.config.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_overrides_defaults() {
        let config = Config::from_json(
            r##"{
                "border": "#010203",
                "border_weight": 3,
                "prompt": {
                    "background": "#112233",
                    "border": "#445566"
                },
                "non_selected": {
                    "background": "#202124",
                    "secondary": { "foreground": "#778899" }
                },
                "font": "Consolas",
                "font_size": 22,
                "window_width": 900,
                "candidate_count": 7
            }"##,
        )
        .unwrap();

        assert_eq!(config.border, Rgb::new(0x01, 0x02, 0x03));
        assert_eq!(config.border_weight, 3);
        assert_eq!(config.prompt.background, Rgba::new(0x11, 0x22, 0x33, 0xff));
        assert_eq!(
            config.prompt.foreground,
            Config::default().prompt.foreground
        );
        assert_eq!(config.prompt_border, Rgb::new(0x44, 0x55, 0x66));
        assert_eq!(
            config.non_selected_secondary,
            Some(Colors {
                background: Rgba::new(0x20, 0x21, 0x24, 0xff),
                foreground: Rgb::new(0x77, 0x88, 0x99),
            })
        );
        assert_eq!(config.font, "Consolas");
        assert_eq!(config.font_size, 22);
        assert_eq!(config.window_width, 900);
        assert_eq!(config.candidate_count, 7);
    }

    #[test]
    fn omitted_secondary_style_falls_back_to_primary() {
        let config = Config::from_json(
            r##"{
                "non_selected": {
                    "background": "#112233",
                    "foreground": "#445566"
                }
            }"##,
        )
        .unwrap();

        assert_eq!(config.non_selected_secondary, None);
        assert_eq!(
            config.non_selected.background,
            Rgba::new(0x11, 0x22, 0x33, 0xff)
        );
        assert_eq!(config.non_selected.foreground, Rgb::new(0x44, 0x55, 0x66));
    }

    #[test]
    fn style_components_fall_back_to_global_colors() {
        let config = Config::from_json(
            r##"{
                "background": "#101112",
                "foreground": "#F0F1F2",
                "prompt": { "border": "#333333" },
                "selected": { "foreground": "#ABCDEF" },
                "non_selected": {
                    "secondary": { "background": "#202122" }
                }
            }"##,
        )
        .unwrap();

        let global = Colors {
            background: Rgba::new(0x10, 0x11, 0x12, 0xff),
            foreground: Rgb::new(0xf0, 0xf1, 0xf2),
        };
        assert_eq!(config.prompt, global);
        assert_eq!(config.selected.background, global.background);
        assert_eq!(config.selected.foreground, Rgb::new(0xab, 0xcd, 0xef));
        assert_eq!(config.non_selected, global);
        assert_eq!(
            config.non_selected_secondary,
            Some(Colors {
                background: Rgba::new(0x20, 0x21, 0x22, 0xff),
                foreground: global.foreground,
            })
        );
    }

    #[test]
    fn invalid_values_are_rejected() {
        assert!(Config::from_json(r#"{ "font_size": 0 }"#).is_err());
        assert!(Config::from_json(r#"{ "border_weight": 33 }"#).is_err());
        assert!(Config::from_json(r#"{ "window_width": 100 }"#).is_err());
        assert!(Config::from_json(r#"{ "candidate_count": 0 }"#).is_err());
        assert!(Config::from_json(r#"{ "prompt": { "foreground": "red" } }"#).is_err());
    }

    #[test]
    fn background_colors_accept_alpha_but_foregrounds_do_not() {
        let config = Config::from_json(
            r##"{
                "background": "#10203040",
                "selected": { "background": "#A0B0C080" },
                "non_selected": {
                    "secondary": { "background": "#01020300" }
                }
            }"##,
        )
        .unwrap();

        assert_eq!(config.background, Rgba::new(0x10, 0x20, 0x30, 0x40));
        assert_eq!(
            config.selected.background,
            Rgba::new(0xa0, 0xb0, 0xc0, 0x80)
        );
        assert_eq!(
            config.non_selected_secondary.unwrap().background,
            Rgba::new(0x01, 0x02, 0x03, 0x00)
        );
        assert!(Config::from_json(r##"{ "foreground": "#FFFFFF80" }"##).is_err());
    }

    #[test]
    fn padding_accepts_uniform_and_per_side_values() {
        let uniform = Config::from_json(
            r#"{
                "prompt": { "padding": 12 },
                "candidate": { "padding": 7 }
            }"#,
        )
        .unwrap();
        assert_eq!(uniform.prompt_padding, Padding::all(12));
        assert_eq!(uniform.candidate_padding, Padding::all(7));

        let per_side = Config::from_json(
            r#"{
                "prompt": { "padding": { "left": 20, "bottom": 4 } },
                "candidate": { "padding": { "top": 3, "right": 9 } }
            }"#,
        )
        .unwrap();
        assert_eq!(per_side.prompt_padding, Padding::new(20, 0, 0, 4));
        assert_eq!(per_side.candidate_padding, Padding::new(0, 9, 3, 0));
    }

    #[test]
    fn omitted_padding_defaults_to_zero() {
        let config = Config::from_json(r#"{ "font_size": 30 }"#).unwrap();
        assert_eq!(config.prompt_padding, Padding::default());
        assert_eq!(config.candidate_padding, Padding::default());
    }

    #[test]
    fn invalid_padding_is_rejected() {
        assert!(Config::from_json(r#"{ "prompt": { "padding": 4097 } }"#).is_err());
        assert!(Config::from_json(r#"{ "candidate": { "padding": { "x": 1 } } }"#).is_err());
    }

    #[test]
    fn parses_command_line_options() {
        assert_eq!(
            parse_arguments([
                OsString::from("--config"),
                OsString::from("menu.json"),
                OsString::from("--prompt"),
                OsString::from("Run"),
                OsString::from("--initial-text"),
                OsString::from("fir"),
                OsString::from("--reverse"),
            ])
            .unwrap(),
            Arguments {
                config_path: Some(PathBuf::from("menu.json")),
                prompt: "Run".to_owned(),
                input_separator: '\n',
                escape_newlines: false,
                initial_text: "fir".to_owned(),
                reverse: true,
            }
        );
        assert_eq!(
            parse_arguments([
                OsString::from("--config=other.json"),
                OsString::from("--prompt=Choose"),
                OsString::from("--initial-text=term"),
            ])
            .unwrap(),
            Arguments {
                config_path: Some(PathBuf::from("other.json")),
                prompt: "Choose".to_owned(),
                input_separator: '\n',
                escape_newlines: false,
                initial_text: "term".to_owned(),
                reverse: false,
            }
        );
        let defaults = parse_arguments([]).unwrap();
        assert_eq!(defaults.prompt, "");
        assert_eq!(defaults.initial_text, "");
        assert!(!defaults.reverse);
        assert!(
            parse_arguments([OsString::from("--escape-newlines")])
                .unwrap()
                .escape_newlines
        );
        assert_eq!(
            parse_arguments([OsString::from("--input-separator"), OsString::from("|"),])
                .unwrap()
                .input_separator,
            '|'
        );
        assert_eq!(
            parse_arguments([OsString::from("--separator=🦀")])
                .unwrap()
                .input_separator,
            '🦀'
        );
        assert!(parse_arguments([OsString::from("--prompt")]).is_err());
        assert!(parse_arguments([OsString::from("--initial-text")]).is_err());
        assert!(parse_arguments([
            OsString::from("--initial-text=one"),
            OsString::from("--initial-text=two"),
        ])
        .is_err());
        assert!(parse_arguments([
            OsString::from("--escape-newlines"),
            OsString::from("--escape-newlines"),
        ])
        .is_err());
        assert!(parse_arguments([
            OsString::from("--reverse"),
            OsString::from("--reverse"),
        ])
        .is_err());
        assert!(parse_arguments([
            OsString::from("--escape-newlines"),
            OsString::from("--separator=|"),
        ])
        .is_err());
        assert!(parse_arguments([OsString::from("-s")]).is_err());
        assert!(parse_arguments([OsString::from("--separator=")]).is_err());
        assert!(
            parse_arguments([OsString::from("--input-separator"), OsString::from("ab"),]).is_err()
        );
        assert!(parse_arguments([
            OsString::from("-p"),
            OsString::from("one"),
            OsString::from("--prompt=two"),
        ])
        .is_err());
    }
}
