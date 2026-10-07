use chrono::Datelike;
use serde::{Deserialize, Serialize};

/// The screen gct opens on. Settings is the default, so new users see it first.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StartScreen {
    #[default]
    Settings,
    Main,
}

/// The colour theme. Palettes live in `tui::theme`; add a variant here and an arm there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    #[serde(alias = "green")]
    Matcha,
    #[serde(alias = "ocean")]
    Sora,
    #[serde(alias = "amber")]
    Kitsune,
    #[serde(alias = "rose")]
    Sakura,
    #[serde(alias = "violet")]
    Shinobi,
    #[serde(alias = "mono")]
    Kage,
}

impl Theme {
    /// Every theme, in the order Settings cycles through them.
    pub const ALL: [Theme; 6] = [
        Theme::Matcha,
        Theme::Sora,
        Theme::Kitsune,
        Theme::Sakura,
        Theme::Shinobi,
        Theme::Kage,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Theme::Matcha => "Matcha",
            Theme::Sora => "Sora",
            Theme::Kitsune => "Kitsune",
            Theme::Sakura => "Sakura",
            Theme::Shinobi => "Shinobi",
            Theme::Kage => "Kage",
        }
    }

    pub fn next(self) -> Theme {
        let index = Self::ALL
            .iter()
            .position(|theme| *theme == self)
            .unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }
}

/// A saved branch and message, applied from the presets screen.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub branch: String,
    pub message: String,
}

/// Most presets kept, so the config and the list stay small.
pub const MAX_PRESETS: usize = 50;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Config {
    pub last_date: String,
    pub last_branch: String,
    pub last_message: String,
    #[serde(default)]
    pub accounts: Vec<crate::accounts::Account>,
    #[serde(default)]
    pub active_account: Option<String>,
    #[serde(default)]
    pub original: Option<crate::accounts::Original>,
    #[serde(default)]
    pub start_screen: StartScreen,
    #[serde(default, deserialize_with = "lenient_theme")]
    pub theme: Theme,
    #[serde(default)]
    pub presets: Vec<Preset>,
}

/// An unknown or foreign theme value falls back to the default, so it cannot stop gct from starting.
fn lenient_theme<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Theme, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// First problem with a new preset, or None when it can be saved.
pub fn preset_problem(
    name: &str,
    branch: &str,
    message: &str,
    existing: &[Preset],
) -> Option<&'static str> {
    let name = name.trim();
    if name.is_empty() {
        Some("Name the preset")
    } else if name.chars().count() > 40 {
        Some("Keep the preset name to 40 characters")
    } else if existing.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
        Some("A preset with that name already exists")
    } else if existing.len() >= MAX_PRESETS {
        Some("Delete a preset before saving another")
    } else if branch.trim().is_empty() {
        Some("Choose a branch before saving a preset")
    } else if let Some(problem) = branch_problem(branch) {
        Some(problem)
    } else if message.trim().is_empty() {
        Some("Write a commit message before saving a preset")
    } else {
        None
    }
}

#[derive(Clone, Debug)]
pub struct Values {
    pub date: String,
    pub time: String,
    pub branch: String,
    pub message: String,
    pub amend: bool,
    pub dry_run: bool,
}

pub fn initial_values(config: Config, branch: &str) -> Values {
    let (date, time) = config
        .last_date
        .split_once(' ')
        .map_or((String::new(), String::new()), |(date, time)| {
            (date.into(), time.into())
        });
    Values {
        date,
        time,
        branch: if config.last_branch.is_empty() {
            branch.into()
        } else {
            config.last_branch
        },
        message: config.last_message,
        amend: false,
        dry_run: false,
    }
}

pub fn valid_date(value: &str) -> bool {
    let parts: Vec<_> = value.split('-').collect();
    if parts.len() != 3 || parts[0].len() != 4 || parts[1].len() != 2 || parts[2].len() != 2 {
        return false;
    }
    // str::parse accepts a leading '+', which git would then reject after staging.
    if !parts
        .iter()
        .all(|part| part.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let Ok(year) = parts[0].parse::<i32>() else {
        return false;
    };
    let Ok(month) = parts[1].parse::<u32>() else {
        return false;
    };
    let Ok(day) = parts[2].parse::<u32>() else {
        return false;
    };
    if !(1..=12).contains(&month) || day == 0 {
        return false;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    day <= days[(month - 1) as usize]
}

pub fn valid_time(value: &str) -> bool {
    let parts: Vec<_> = value.split(':').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|part| part.len() != 2 || !part.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    let Ok(hour) = parts[0].parse::<u32>() else {
        return false;
    };
    let Ok(minute) = parts[1].parse::<u32>() else {
        return false;
    };
    let Ok(second) = parts[2].parse::<u32>() else {
        return false;
    };
    hour < 24 && minute < 60 && second < 60
}

/// Why a branch name cannot be pushed, or None. Names with ':' or '+' would turn the push into a
/// delete (":main") or a forced push ("+main"); a leading '-' would be read as a flag.
pub fn branch_problem(branch: &str) -> Option<&'static str> {
    let branch = branch.trim();
    if branch.starts_with('-') {
        Some("Branch names cannot start with '-'")
    } else if branch
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || ":+~^?*[\\".contains(c))
    {
        Some("Branch names cannot contain spaces or any of : + ~ ^ ? * [ \\")
    } else if branch.contains("..")
        || branch.contains("@{")
        || branch.starts_with('/')
        || branch.ends_with(['/', '.'])
        || branch.ends_with(".lock")
    {
        Some("That is not a valid branch name")
    } else {
        None
    }
}

/// First problem that stops a commit, or None when the values are ready.
pub fn first_problem(values: &Values) -> Option<&'static str> {
    if !valid_date(&values.date) {
        Some("Please set a valid date")
    } else if !valid_time(&values.time) {
        Some("Please set a valid time (HH:MM:SS)")
    } else if values.branch.trim().is_empty() {
        Some("Please choose a branch")
    } else if let Some(problem) = branch_problem(&values.branch) {
        Some(problem)
    } else if values.message.trim().is_empty() {
        Some("Please write a commit message")
    } else {
        None
    }
}

pub fn current_year() -> String {
    chrono::Local::now().year().to_string()
}

/// Appends `-ml` items as a bullet body. Items are marked, in order of preference, by
/// newlines, by spaced dashes (`- one - two`), or by a dash after a space (`-one -two`).
/// The spaced and per-line forms let an item mention flags like `-d`; `--` never splits.
pub fn with_bullets(message: &str, list: &str) -> String {
    let list = list.trim();
    let items: Vec<&str> = if list.contains('\n') {
        list.lines().collect()
    } else if list.starts_with("- ") || list.contains(" - ") {
        list.split(" - ").collect()
    } else {
        split_compact(list)
    };
    let bullets: Vec<String> = items
        .iter()
        .map(|item| item.trim())
        // Drop the item's own dash marker, but keep a leading flag like `--push` whole.
        .map(|item| {
            item.strip_prefix('-')
                .filter(|rest| !rest.starts_with('-'))
                .unwrap_or(item)
                .trim()
        })
        .filter(|item| !item.is_empty())
        .map(|item| format!("- {item}"))
        .collect();
    if bullets.is_empty() {
        message.trim().into()
    } else {
        format!("{}\n\n{}", message.trim(), bullets.join("\n"))
    }
}

/// Splits `-one -two` before each dash that starts the text or follows whitespace, unless it
/// begins `--`. Byte indexing is safe: `-` and ASCII whitespace never occur inside UTF-8 sequences.
fn split_compact(list: &str) -> Vec<&str> {
    let bytes = list.as_bytes();
    let mut starts: Vec<usize> = (0..bytes.len())
        .filter(|&i| {
            bytes[i] == b'-'
                && (i == 0 || bytes[i - 1].is_ascii_whitespace())
                && bytes.get(i + 1) != Some(&b'-')
        })
        .collect();
    if starts.first() != Some(&0) {
        starts.insert(0, 0);
    }
    starts.push(bytes.len());
    starts.windows(2).map(|w| &list[w[0]..w[1]]).collect()
}

#[cfg(test)]
mod tests {
    use super::{preset_problem, with_bullets, Config, Preset, StartScreen, Theme};

    #[test]
    fn theme_defaults_to_matcha_and_cycles_back_to_itself() {
        let old: Config =
            serde_json::from_str(r#"{"last_date":"","last_branch":"","last_message":""}"#).unwrap();
        assert_eq!(old.theme, Theme::Matcha);
        // Names saved by earlier versions still load.
        let saved: Config = serde_json::from_str(
            r#"{"last_date":"","last_branch":"","last_message":"","theme":"ocean"}"#,
        )
        .unwrap();
        assert_eq!(saved.theme, Theme::Sora);
        // Stepping through every theme must come back to the first one.
        let back = (0..Theme::ALL.len()).fold(Theme::Matcha, |theme, _| theme.next());
        assert_eq!(back, Theme::Matcha);
    }

    #[test]
    fn unknown_theme_values_fall_back_to_green() {
        // The shape found in a real config file, and a misspelt name.
        for theme in [r#"{"accent":null}"#, r#""plum""#] {
            let json =
                format!(r#"{{"last_date":"","last_branch":"","last_message":"","theme":{theme}}}"#);
            let config: Config = serde_json::from_str(&json).unwrap();
            assert_eq!(config.theme, Theme::Matcha, "{theme}");
        }
    }

    #[test]
    fn preset_rules_block_bad_or_duplicate_presets() {
        let saved = [Preset {
            name: "Work".into(),
            branch: "main".into(),
            message: "m".into(),
        }];
        assert_eq!(preset_problem("Home", "main", "msg", &saved), None);
        assert!(preset_problem("  ", "main", "msg", &saved).is_some());
        assert!(
            preset_problem("work", "main", "msg", &saved).is_some(),
            "names are case-insensitive"
        );
        assert!(preset_problem("Home", "", "msg", &saved).is_some());
        assert!(preset_problem("Home", "--mirror", "msg", &saved).is_some());
        assert!(preset_problem("Home", "main", " ", &saved).is_some());
        assert!(preset_problem(&"x".repeat(41), "main", "msg", &saved).is_some());
    }

    #[test]
    fn start_screen_defaults_to_settings_and_survives_old_files() {
        // A config written before the setting existed has no start_screen key.
        let old: Config =
            serde_json::from_str(r#"{"last_date":"","last_branch":"","last_message":""}"#).unwrap();
        assert_eq!(old.start_screen, StartScreen::Settings);
        let saved = serde_json::to_string(&Config {
            start_screen: StartScreen::Main,
            ..old
        })
        .unwrap();
        assert!(saved.contains(r#""start_screen":"main""#));
        let back: Config = serde_json::from_str(&saved).unwrap();
        assert_eq!(back.start_screen, StartScreen::Main);
    }

    #[test]
    fn bullets() {
        let b = |list| with_bullets("feat: x", list);
        assert_eq!(
            b("-integrate login -integrate log-in"),
            "feat: x\n\n- integrate login\n- integrate log-in"
        );
        assert_eq!(b("  "), "feat: x");
        // Spaced dashes: items may mention flags.
        assert_eq!(
            b("- commit with -d -t without the TUI - gct --agent prints it"),
            "feat: x\n\n- commit with -d -t without the TUI\n- gct --agent prints it"
        );
        // One item per line.
        assert_eq!(b("-a uses -d\n\t- b"), "feat: x\n\n- a uses -d\n- b");
        // Compact form never splits on `--`, and keeps unicode intact.
        assert_eq!(
            b("-run gct --agent -ünï"),
            "feat: x\n\n- run gct --agent\n- ünï"
        );
        assert_eq!(b("no dash -two"), "feat: x\n\n- no dash\n- two");
        // An item may start with a flag.
        assert_eq!(b("- a - --push pushes"), "feat: x\n\n- a\n- --push pushes");
        assert_eq!(b("--push first\n- b"), "feat: x\n\n- --push first\n- b");
    }

    #[test]
    fn branch_cannot_change_what_a_push_does() {
        use super::branch_problem;
        assert_eq!(branch_problem("feature/ok-1"), None);
        for bad in [
            ":main",
            "+main",
            "main:other",
            "-f",
            "a b",
            "a..b",
            "x.lock",
            "a/",
            "a\\b",
            "x@{1}",
        ] {
            assert!(branch_problem(bad).is_some(), "{bad} must be refused");
        }
    }

    #[test]
    fn branch_cannot_look_like_a_flag() {
        use super::{first_problem, Values};
        let values = |branch: &str| Values {
            date: "2026-12-06".into(),
            time: "10:00:00".into(),
            branch: branch.into(),
            message: "feat: x".into(),
            amend: false,
            dry_run: false,
        };
        assert_eq!(first_problem(&values("main")), None);
        assert!(first_problem(&values("--mirror")).is_some());
        assert!(first_problem(&values(" -f")).is_some());
    }

    #[test]
    fn date_and_time_are_plain_digits() {
        use super::{valid_date, valid_time};
        assert!(valid_date("2026-12-06"));
        assert!(!valid_date("2026-+1-05"));
        assert!(valid_time("10:00:00"));
        assert!(!valid_time("+1:00:00"));
    }
}
