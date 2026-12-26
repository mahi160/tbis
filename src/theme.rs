//! App themes, backed by [`assets/themes/tbis.json`].
//!
//! Each theme sets the color [`ROLES`] (OKLCH or hex) and font families; type, radius,
//! gaps and heights are the shared constants in [`design::tokens`]. Before gpui-kit reads the file, [`kit_file`] converts the roles to hex and
//! expands them into gpui-kit's own color keys, so gpui-kit components and ours draw
//! from the same roles. The tests hold every theme to the roles and to WCAG contrast
//! minimums.
//! Adding a theme is: add it to the JSON, then list its name in [`NAMES`].
//!
//! The user's own theme ([`CUSTOM`]) has the same shape; anything it
//! leaves out comes from the bundled default theme of its mode ([`parse_custom`]).

use std::rc::Rc;

use gpui_kit::component::{Theme, ThemeConfig, ThemeRegistry, oklch};
use gpui_kit::{App, Rgba};
use serde_json::{Map, Value};

use crate::config::{Config, Settings};
use crate::design;

/// Theme names as in the JSON's `"name"`, also the Settings labels. First is the default.
pub const NAMES: [&str; 4] = [
    "Plesio Lagoon",
    "Raptor Night",
    "Stego Moss",
    "Fossil Slate",
];

/// Name (and Settings label) of the user's own theme, `Config::custom_theme`.
pub const CUSTOM: &str = "Custom";

/// Bundled theme `name` refers to; the default when unknown.
fn resolve(name: &str) -> &'static str {
    NAMES.into_iter().find(|n| *n == name).unwrap_or(NAMES[0])
}

/// The theme `settings` select: [`CUSTOM`] while its JSON parses, else a bundled one.
pub fn active(settings: &Settings) -> &'static str {
    let name = settings.theme.as_deref().unwrap_or_default();
    shown(name, settings.custom_theme.as_deref())
}

/// The theme that selecting `name` shows: [`CUSTOM`] while `custom` parses, else a
/// bundled one.
pub fn shown(name: &str, custom: Option<&str>) -> &'static str {
    if name == CUSTOM && custom.is_some_and(|json| parse_custom(json).is_ok()) {
        CUSTOM
    } else {
        resolve(name)
    }
}

const FILE: &str = include_str!("../assets/themes/tbis.json");

/// [`FILE`] parsed once; `parse_custom` reads it on every keystroke in the editor.
fn file() -> &'static Value {
    static PARSED: std::sync::LazyLock<Value> = std::sync::LazyLock::new(|| {
        serde_json::from_str(FILE).expect("bundled theme file must parse")
    });
    &PARSED
}

/// Keys a theme sets; `colors` holds [`ROLES`].
const THEME_KEYS: [&str; 5] = ["name", "mode", "font.family", "mono_font.family", "colors"];

/// The color roles every theme sets, and nothing else (`KIT_KEYS` maps each one).
const ROLES: [&str; 15] = [
    "background",
    "foreground",
    "surface.background", // cards, menus, popovers
    "muted.background",   // fills: tab strip, tiles, chips
    "muted.foreground",
    "border",
    "border.subtle", // window, bar and row dividers
    "hover.background",
    "active.background",
    "selection.background",
    "primary.background", // also links, progress, charts, the rating star
    "primary.foreground",
    "focus", // focus ring and caret
    "danger.background",
    "danger.foreground",
];

/// gpui-kit color key and the role it takes.
const KIT_KEYS: [(&str, &str); 44] = [
    ("background", "background"),
    ("foreground", "foreground"),
    ("popover.background", "surface.background"),
    ("popover.foreground", "foreground"),
    ("muted.background", "muted.background"),
    ("muted.foreground", "muted.foreground"),
    ("skeleton.background", "muted.background"),
    ("secondary.background", "muted.background"),
    ("secondary.foreground", "foreground"),
    ("secondary.hover.background", "hover.background"),
    ("secondary.active.background", "active.background"),
    // shadcn's accent is the hover fill (ghost buttons, menu items)
    ("accent.background", "hover.background"),
    ("accent.foreground", "foreground"),
    ("list.hover.background", "hover.background"),
    ("list.active.background", "active.background"),
    ("switch.background", "active.background"),
    ("title_bar.background", "background"),
    ("sidebar.background", "background"),
    ("sidebar.foreground", "foreground"),
    ("status_bar.background", "background"),
    ("border", "border"),
    ("input.border", "border"),
    ("scrollbar.thumb.background", "border"),
    ("window.border", "border.subtle"),
    ("title_bar.border", "border.subtle"),
    ("sidebar.border", "border.subtle"),
    ("status_bar.border", "border.subtle"),
    ("table.row.border", "border.subtle"),
    ("selection.background", "selection.background"),
    ("ring", "focus"),
    ("caret", "focus"),
    ("primary.background", "primary.background"),
    ("primary.foreground", "primary.foreground"),
    ("link", "primary.background"),
    ("warning.background", "primary.background"),
    ("progress.bar.background", "primary.background"),
    ("slider.background", "primary.background"),
    ("chart.1", "primary.background"),
    ("chart.2", "primary.background"),
    ("chart.3", "primary.background"),
    ("chart.4", "primary.background"),
    ("chart.5", "primary.background"),
    ("danger.background", "danger.background"),
    ("danger.foreground", "danger.foreground"),
];

/// A role value as gpui-kit reads it: hex as is, `oklch(L C H)` converted to `#rrggbb`
/// (gpui-kit reads only hex and palette names).
fn parse_color(value: &str) -> Result<String, String> {
    if value.starts_with('#') {
        let color = Rgba::try_from(value).map_err(|_| format!("{value:?} is not a hex color"))?;
        if color.a != 1. {
            return Err(format!("{value:?} is not opaque"));
        }
        return Ok(value.to_owned());
    }
    let bad = || format!("{value:?} is neither hex (#rrggbb) nor oklch(L C H)");
    let args = value
        .strip_prefix("oklch(")
        .and_then(|v| v.strip_suffix(')'))
        .ok_or_else(bad)?;
    let parts = args
        .split_whitespace()
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| bad())?;
    let [l, c, h] = parts[..] else {
        return Err(bad());
    };
    // `NaN` and `inf` parse, and would clamp to some color
    if !parts.iter().all(|part| part.is_finite()) {
        return Err(bad());
    }
    let rgb = Rgba::from(oklch(l, c, h));
    let byte = |x: f32| (x.clamp(0., 1.) * 255.).round() as u8;
    Ok(format!(
        "#{:02x}{:02x}{:02x}",
        byte(rgb.r),
        byte(rgb.g),
        byte(rgb.b)
    ))
}

/// [`parse_color`] for a value already validated (bundled or parsed themes).
fn hex(value: &str) -> String {
    parse_color(value).unwrap_or_else(|err| panic!("bad theme color: {err}"))
}

/// `theme`'s roles expanded into gpui-kit's color keys, as gpui-kit reads them.
fn kit_theme(theme: &mut Value) {
    let dark = theme["mode"] == "dark";
    let role = |key: &str| {
        hex(theme["colors"][key]
            .as_str()
            .unwrap_or_else(|| panic!("{} misses color role {key}", theme["name"])))
    };
    let mut colors: Map<String, Value> = KIT_KEYS
        .iter()
        .map(|(kit, r)| (kit.to_string(), Value::from(role(r))))
        .collect();
    // light knob on dark tracks; on light themes the raised surface
    let thumb = role(if dark {
        "foreground"
    } else {
        "surface.background"
    });
    colors.insert("switch.thumb.background".into(), thumb.into());
    theme["colors"] = Value::Object(colors);
}

/// The theme file as gpui-kit reads it: each theme's roles expanded into its color keys.
fn kit_file() -> String {
    let mut file = file().clone();
    for theme in file["themes"].as_array_mut().expect("themes array") {
        kit_theme(theme);
    }
    file.to_string()
}

/// Bundled theme `name` in the shareable shape, with only its [`THEME_KEYS`].
fn bundled(name: &str) -> Value {
    let theme = file()["themes"]
        .as_array()
        .expect("themes array")
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("theme {name:?} not in the theme file"));
    Value::Object(
        THEME_KEYS
            .iter()
            .filter_map(|k| theme.get(*k).map(|v| (k.to_string(), v.clone())))
            .collect(),
    )
}

/// Longest custom theme read; a theme is a few KB.
pub const MAX_CUSTOM_BYTES: usize = 256 * 1024;

/// A pasted or imported theme (an object, or a theme file whose first theme is used),
/// validated and completed: keys it leaves out come from the bundled default theme of
/// its mode. Errs with a message for the user.
pub fn parse_custom(json: &str) -> Result<Value, String> {
    // before parsing: the editor checks on every keystroke and paste
    if json.len() > MAX_CUSTOM_BYTES {
        return Err("Too large for a theme".into());
    }
    let value: Value =
        serde_json::from_str(json).map_err(|err| format!("Not valid JSON: {err}"))?;
    let file_themes = value.get("themes");
    let theme = match file_themes {
        Some(themes) => themes.get(0).ok_or("The theme file has no themes")?,
        None => &value,
    };
    let theme = theme
        .as_object()
        .ok_or("A theme is a JSON object, like the one Copy as JSON gives")?;
    if let Some((key, _)) = theme.iter().find(|(key, value)| match key.as_str() {
        "is_default" => file_themes.is_none(),
        // Accept older custom themes without applying their radius.
        "radius" => !value.as_f64().is_some_and(|r| (0. ..=16.).contains(&r)),
        key => !THEME_KEYS.contains(&key),
    }) {
        return Err(format!(
            "Unknown key \"{key}\"; a theme sets {}",
            THEME_KEYS.join(", ")
        ));
    }
    let mode = match theme.get("mode") {
        None => "dark",
        Some(Value::String(mode)) if mode == "dark" || mode == "light" => mode.as_str(),
        Some(_) => return Err("\"mode\" is \"dark\" or \"light\"".into()),
    };
    let base = NAMES
        .into_iter()
        .find(|n| bundled(n)["mode"] == mode)
        .expect("a bundled theme for each mode");
    let mut entry = bundled(base);
    entry["name"] = CUSTOM.into();
    for key in ["name", "font.family", "mono_font.family"] {
        match theme.get(key) {
            None => {}
            Some(Value::String(s)) if !s.trim().is_empty() => entry[key] = s.as_str().into(),
            Some(_) => return Err(format!("\"{key}\" is a non-empty string")),
        }
    }
    if let Some(colors) = theme.get("colors") {
        let colors = colors
            .as_object()
            .ok_or("\"colors\" is an object of color roles")?;
        for (role, value) in colors {
            if !ROLES.contains(&role.as_str()) {
                return Err(format!(
                    "Unknown color role \"{role}\"; the roles are {}",
                    ROLES.join(", ")
                ));
            }
            let value = value
                .as_str()
                .ok_or_else(|| format!("\"{role}\" is a color string"))?;
            parse_color(value).map_err(|err| format!("\"{role}\": {err}"))?;
            entry["colors"][role] = value.into();
        }
    }
    Ok(entry)
}

/// Theme `name` as shareable JSON: the custom theme when selected and valid, else the
/// bundled one.
pub fn export(name: &str, custom: Option<&str>) -> String {
    let theme = custom
        .filter(|_| name == CUSTOM)
        .and_then(|json| parse_custom(json).ok())
        .unwrap_or_else(|| bundled(resolve(name)));
    serde_json::to_string_pretty(&theme).expect("theme serializes")
}

/// Role pairs and the contrast each needs: body text AAA (7), meta and label text AA
/// (4.5), primary as hover-title text and danger as error text (4.5), focus as UI component (3, WCAG 1.4.11),
/// and fill/border steps that stay visible.
const CONTRAST: [(&str, &str, f64); 15] = [
    ("foreground", "background", 7.),
    ("foreground", "surface.background", 7.),
    ("muted.foreground", "background", 4.5),
    ("muted.foreground", "muted.background", 4.5),
    ("primary.foreground", "primary.background", 4.5),
    ("danger.foreground", "danger.background", 4.5),
    ("primary.background", "background", 4.5),
    ("focus", "background", 3.),
    // error text is drawn in the danger fill, on the page and on cards
    ("danger.background", "background", 4.5),
    ("danger.background", "surface.background", 4.5),
    ("surface.background", "background", 1.08),
    ("border", "background", 1.3),
    ("border.subtle", "background", 1.15),
    ("hover.background", "muted.background", 1.05),
    ("active.background", "hover.background", 1.05),
];

/// WCAG 2.x relative luminance of a hex color.
fn luminance(hex: &str) -> f64 {
    let rgb = Rgba::try_from(hex).expect("hex color");
    let channel = |c: f32| {
        let c = f64::from(c);
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(rgb.r) + 0.7152 * channel(rgb.g) + 0.0722 * channel(rgb.b)
}

fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// [`CONTRAST`] pairs `theme` (complete, from [`parse_custom`]) falls short on, for the user.
pub fn contrast_warnings(theme: &Value) -> Vec<String> {
    let color = |role: &str| {
        hex(theme["colors"][role]
            .as_str()
            .expect("theme sets every role"))
    };
    CONTRAST
        .iter()
        .filter_map(|&(a, b, min)| {
            let ratio = contrast(&color(a), &color(b));
            (ratio < min).then(|| format!("{a} on {b}: {ratio:.2}:1, recommended {min}:1"))
        })
        .collect()
}

/// gpui-kit config of the custom theme `json`, or `None` when it is invalid.
fn custom_config(json: &str, cx: &App) -> Option<ThemeConfig> {
    let mut theme = parse_custom(json)
        .inspect_err(|err| crate::log::write(&format!("custom theme ignored: {err}")))
        .ok()?;
    theme["name"] = CUSTOM.into();
    kit_theme(&mut theme);
    let mut config: ThemeConfig =
        serde_json::from_value(theme).expect("expanded theme matches gpui-kit's schema");
    // a family the system lacks would render in gpui's fallback, not the app font
    let fonts = cx.text_system().all_font_names();
    for family in [&mut config.font_family, &mut config.mono_font_family] {
        if family
            .as_ref()
            .is_some_and(|f| !fonts.iter().any(|n| n == f.as_ref()))
        {
            *family = Some(crate::fonts::FAMILY.into());
        }
    }
    Some(config)
}

/// Registers the bundled themes and activates the one `config` selects.
pub fn init(config: &Config, cx: &mut App) {
    ThemeRegistry::global_mut(cx)
        .load_themes_from_str(&kit_file())
        .expect("bundled theme file must parse");
    let settings = &config.settings;
    apply(active(settings), settings.custom_theme.as_deref(), cx);
}

/// Activates theme `name`: [`CUSTOM`] from `custom`'s JSON, else a bundled theme
/// (default when unknown or the custom JSON is invalid). Redraws every window.
pub fn apply(name: &str, custom: Option<&str>, cx: &mut App) {
    let design = design::tokens();
    let custom = custom
        .filter(|_| name == CUSTOM)
        .and_then(|json| custom_config(json, cx));
    let mut config = match custom {
        Some(config) => Rc::new(config),
        None => {
            let name = resolve(name);
            ThemeRegistry::global(cx)
                .themes()
                .get(name)
                .cloned()
                .unwrap_or_else(|| panic!("theme {name:?} not found among registered themes"))
        }
    };
    // gpui-kit's own sizes follow the design: its controls use text-sm (0.875rem), so
    // rem is set to make that the body size; both kit radii are the one radius
    let kit = Rc::make_mut(&mut config);
    kit.font_size = Some(design.text.body / 0.875);
    kit.radius = Some(design.radius.round() as usize);
    kit.radius_lg = kit.radius;
    let mode = config.mode;
    // stores config as the mode's theme; change() then applies it and syncs the Base layer
    Theme::global_mut(cx).apply_config(&config);
    Theme::change(mode, None, cx);
    cx.refresh_windows();
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_color_or_theme_out_of_bounds_is_refused() {
        for color in ["oklch(NaN 0 0)", "oklch(0.5 inf 0)", "oklch(0.5 0.1 -inf)"] {
            assert!(super::parse_color(color).is_err(), "{color}");
        }
        assert!(
            super::parse_color("oklch(0.5 0.1 400)").is_ok(),
            "hue wraps"
        );
        let huge = format!("{{}}{}", " ".repeat(super::MAX_CUSTOM_BYTES));
        assert!(parse_custom(&huge).is_err());
    }

    use super::{
        CONTRAST, CUSTOM, FILE, NAMES, ROLES, bundled, contrast, contrast_warnings, export, hex,
        parse_custom, resolve,
    };

    /// Design tokens are constants; a `"design"` key would be silently ignored.
    #[test]
    fn themes_set_no_design() {
        let file: serde_json::Value = serde_json::from_str(FILE).expect("theme file parses");
        for theme in file["themes"].as_array().expect("themes array") {
            assert!(
                theme.get("design").is_none(),
                "{} sets design",
                theme["name"]
            );
        }
    }

    #[test]
    fn unknown_theme_resolves_to_default() {
        assert_eq!(resolve("Fossil Bone"), NAMES[0]);
    }

    #[test]
    fn oklch_converts_to_hex() {
        assert_eq!(hex("oklch(1 0 0)"), "#ffffff");
        assert_eq!(hex("oklch(0 0 0)"), "#000000");
        assert_eq!(hex("#12abef"), "#12abef");
    }

    #[test]
    fn themes_meet_contrast_minimums() {
        let file: serde_json::Value = serde_json::from_str(FILE).expect("theme file parses");
        for theme in file["themes"].as_array().expect("themes array") {
            let color = |role: &str| hex(theme["colors"][role].as_str().expect(role));
            for (a, b, min) in CONTRAST {
                let ratio = contrast(&color(a), &color(b));
                assert!(
                    ratio >= min,
                    "{}: {a} on {b} is {ratio:.2}, needs {min}",
                    theme["name"]
                );
            }
        }
    }

    #[test]
    fn themes_set_exactly_the_color_roles() {
        let file: serde_json::Value = serde_json::from_str(FILE).expect("theme file parses");
        for theme in file["themes"].as_array().expect("themes array") {
            let colors = theme["colors"].as_object().expect("colors object");
            for role in ROLES {
                assert!(colors.contains_key(role), "{} misses {role}", theme["name"]);
            }
            for key in colors.keys() {
                assert!(
                    ROLES.contains(&key.as_str()),
                    "{} sets non-role {key}",
                    theme["name"]
                );
            }
        }
    }

    #[test]
    fn partial_custom_theme_fills_from_the_default_of_its_mode() {
        let theme =
            parse_custom(r##"{"mode": "light", "colors": {"primary.background": "#ff8800"}}"##)
                .unwrap();
        let light = bundled("Fossil Slate");
        assert_eq!(theme["name"], CUSTOM);
        assert_eq!(theme["font.family"], light["font.family"]);
        assert_eq!(theme["colors"]["primary.background"], "#ff8800");
        assert_eq!(theme["colors"]["background"], light["colors"]["background"]);
        let dark = parse_custom("{}").unwrap();
        assert_eq!(dark["colors"], bundled(NAMES[0])["colors"]);
    }

    #[test]
    fn custom_theme_rejects_what_it_cannot_apply() {
        for json in [
            "not json",
            "[]",
            r#"{"spacing": 4}"#,
            r#"{"mode": "dim"}"#,
            r#"{"is_default": true}"#,
            r#"{"radius": 17}"#,
            r#"{"font.family": ""}"#,
            r##"{"colors": {"accent": "#ffffff"}}"##,
            r#"{"colors": {"background": "blue"}}"#,
            r#"{"colors": {"background": "oklch(0.5 0.1)"}}"#,
            r##"{"colors": {"background": "#12"}}"##,
            r##"{"colors": {"foreground": "#ffffff00"}}"##,
        ] {
            assert!(parse_custom(json).is_err(), "{json} parsed");
        }
    }

    #[test]
    fn exported_themes_import_unchanged() {
        for name in NAMES {
            let json = export(name, None);
            let mut theme = parse_custom(&json).unwrap();
            theme["name"] = name.into();
            assert_eq!(theme, bundled(name), "{name}");
            assert!(contrast_warnings(&theme).is_empty(), "{name}");
        }
        let file = format!(r#"{{"themes": [{}]}}"#, export(NAMES[1], None));
        assert_eq!(
            parse_custom(&file).unwrap()["colors"],
            bundled(NAMES[1])["colors"]
        );
        let custom = r##"{"name": "Mine", "colors": {"foreground": "#202020"}}"##;
        assert_eq!(
            parse_custom(&export(CUSTOM, Some(custom))).unwrap(),
            parse_custom(custom).unwrap()
        );
    }

    #[test]
    fn imports_the_bundled_file_without_registry_metadata() {
        assert_eq!(parse_custom(FILE).unwrap(), bundled("Raptor Night"));
    }

    #[test]
    fn legacy_custom_theme_radius_is_ignored() {
        assert_eq!(parse_custom(r#"{"radius": 2}"#), parse_custom("{}"));
    }

    #[test]
    fn low_contrast_is_reported() {
        let theme = parse_custom(r##"{"colors": {"foreground": "#202020"}}"##).unwrap();
        let warnings = contrast_warnings(&theme);
        assert!(
            warnings
                .iter()
                .any(|w| w.starts_with("foreground on background"))
        );
    }
}
