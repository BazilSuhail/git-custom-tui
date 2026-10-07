//! Colour themes. Each theme is two colours, a primary and a secondary. The UI blends the two
//! across its frame, titles, active item and tags; the rest is derived from them. A new theme is
//! one line in `pair` and one name in `Theme`.

use crate::model::Theme;

/// Every colour the UI draws, as `0xRRGGBB`. The UI blends `primary` and `secondary` for most of it.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub primary: u32,
    pub secondary: u32,
    /// Secondary text, footer hints and inactive rows.
    pub muted: u32,
    /// Text drawn on the active item and on the tags.
    pub ink: u32,
    pub success: u32,
    pub warning: u32,
    pub danger: u32,
    /// Mascot rim, middle ring, inner ring, and its eyes and nose.
    pub rim: u32,
    pub mid: u32,
    pub inner: u32,
    pub face: u32,
}

/// Dark text for anything drawn on a theme colour. Reads on every theme's primary and secondary.
const INK: u32 = 0x0b0b10;

/// The two colours a theme is built from.
struct Pair {
    primary: u32,
    secondary: u32,
}

/// The two colours of each theme. Primary carries the frame, titles and the active item;
/// secondary carries warnings, errors and the mascot's rim.
fn pair(theme: Theme) -> Pair {
    let (primary, secondary) = match theme {
        Theme::Sakura => (0xf9a8d4, 0xfff1f2),
        Theme::Sora => (0x7dd3fc, 0xfde047),
        Theme::Kitsune => (0xfb923c, 0xfef3c7),
        Theme::Matcha => (0x34d399, 0xd9f99d),
        Theme::Shinobi => (0xa78bfa, 0xf472b6),
        Theme::Kage => (0xe5e7eb, 0xffffff),
    };
    Pair { primary, secondary }
}

/// The palette for `theme`, with every colour derived from its two.
pub fn palette(theme: Theme) -> Palette {
    let Pair { primary, secondary } = pair(theme);
    Palette {
        primary,
        secondary,
        muted: scale(mix(primary, secondary, 0.5), 0.8),
        ink: INK,
        success: primary,
        warning: secondary,
        danger: secondary,
        rim: secondary,
        mid: primary,
        inner: scale(primary, 0.65),
        face: secondary,
    }
}

/// The colour `t` of the way from `from` to `to` (0.0 is `from`, 1.0 is `to`), channel by channel.
pub fn mix(from: u32, to: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let a = (from >> shift & 0xff) as f32;
        let b = (to >> shift & 0xff) as f32;
        (((a + (b - a) * t).round()) as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

/// `hex` with each channel multiplied by `factor`, so 1.0 keeps the colour and smaller values darken it.
fn scale(hex: u32, factor: f32) -> u32 {
    let channel = |shift: u32| (((hex >> shift & 0xff) as f32 * factor).round() as u32) << shift;
    channel(16) | channel(8) | channel(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A typical dark terminal background.
    const BACKGROUND: u32 = 0x101014;

    /// WCAG contrast ratio between two colours.
    fn contrast(a: u32, b: u32) -> f32 {
        let luminance = |hex: u32| {
            let linear = |channel: u32| {
                let c = channel as f32 / 255.0;
                if c <= 0.03928 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(hex >> 16 & 0xff)
                + 0.7152 * linear(hex >> 8 & 0xff)
                + 0.0722 * linear(hex & 0xff)
        };
        let (light, dark) = (luminance(a), luminance(b));
        (light.max(dark) + 0.05) / (light.min(dark) + 0.05)
    }

    #[test]
    fn every_theme_stays_readable_on_a_dark_terminal() {
        for theme in Theme::ALL {
            let p = palette(theme);
            for (name, hex) in [
                ("primary", p.primary),
                ("secondary", p.secondary),
                ("success", p.success),
                ("warning", p.warning),
                ("danger", p.danger),
            ] {
                assert!(contrast(hex, BACKGROUND) >= 4.5, "{theme:?} {name}");
            }
            assert!(contrast(p.muted, BACKGROUND) >= 3.0, "{theme:?} muted");
            // The active item sweeps from primary to secondary, so ink must read on both ends.
            for end in [p.primary, p.secondary] {
                assert!(contrast(p.ink, end) >= 4.5, "{theme:?} ink on {end:x}");
            }
        }
    }

    #[test]
    fn mix_hits_both_ends_and_the_middle() {
        assert_eq!(mix(0x000000, 0xffffff, 0.0), 0x000000);
        assert_eq!(mix(0x000000, 0xffffff, 1.0), 0xffffff);
        assert_eq!(mix(0x000000, 0xffffff, 0.5), 0x808080);
    }
}
