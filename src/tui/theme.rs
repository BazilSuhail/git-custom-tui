//! Colour palettes, one per theme. Every colour the UI draws comes from one of these,
//! so a new theme is a new `Palette` plus one arm in `palette`.

use crate::model::Theme;

/// One theme's colours, as `0xRRGGBB`.
pub struct Palette {
    /// Panel border and dividers.
    pub frame: u32,
    /// Section titles and the editing field.
    pub accent: u32,
    pub success: u32,
    pub warning: u32,
    pub danger: u32,
    /// Secondary text and inactive rows.
    pub muted: u32,
    /// Background of the active item and of the header tags.
    pub select: u32,
    /// Text drawn on `select`.
    pub ink: u32,
    /// Mascot rim, middle ring, inner ring, and its eyes and nose.
    pub rim: u32,
    pub mid: u32,
    pub inner: u32,
    pub face: u32,
}

const GREEN: Palette = Palette {
    frame: 0x10b981,
    accent: 0x6ee7b7,
    success: 0x10b981,
    warning: 0xa7f3d0,
    danger: 0x34d399,
    muted: 0x3a9d74,
    select: 0x10b981,
    ink: 0x081610,
    rim: 0x6ee7b7,
    mid: 0x10b981,
    inner: 0x059669,
    face: 0xa7f3d0,
};

const OCEAN: Palette = Palette {
    frame: 0x0ea5e9,
    accent: 0x7dd3fc,
    success: 0x22d3ee,
    warning: 0xe0f2fe,
    danger: 0x38bdf8,
    muted: 0x3b7fa6,
    select: 0x0ea5e9,
    ink: 0x04111c,
    rim: 0x7dd3fc,
    mid: 0x0ea5e9,
    inner: 0x0369a1,
    face: 0xe0f2fe,
};

const AMBER: Palette = Palette {
    frame: 0xf59e0b,
    accent: 0xfcd34d,
    success: 0xfbbf24,
    warning: 0xfef3c7,
    danger: 0xf97316,
    muted: 0x9a6b1f,
    select: 0xf59e0b,
    ink: 0x1c1202,
    rim: 0xfcd34d,
    mid: 0xf59e0b,
    inner: 0xb45309,
    face: 0xfef3c7,
};

const ROSE: Palette = Palette {
    frame: 0xf43f5e,
    accent: 0xfda4af,
    success: 0xfb7185,
    warning: 0xfecdd3,
    danger: 0xff6b8a,
    muted: 0xa04a5e,
    select: 0xf43f5e,
    ink: 0x1f0509,
    rim: 0xfda4af,
    mid: 0xf43f5e,
    inner: 0xbe123c,
    face: 0xffe4e6,
};

const VIOLET: Palette = Palette {
    frame: 0x8b5cf6,
    accent: 0xc4b5fd,
    success: 0xa78bfa,
    warning: 0xede9fe,
    danger: 0xc084fc,
    muted: 0x7c5fb0,
    select: 0x8b5cf6,
    ink: 0x0f0520,
    rim: 0xc4b5fd,
    mid: 0x8b5cf6,
    inner: 0x6d28d9,
    face: 0xede9fe,
};

const MONO: Palette = Palette {
    frame: 0x9ca3af,
    accent: 0xe5e7eb,
    success: 0xd1d5db,
    warning: 0xf3f4f6,
    danger: 0xffffff,
    muted: 0x6b7280,
    select: 0xe5e7eb,
    ink: 0x111111,
    rim: 0xe5e7eb,
    mid: 0x9ca3af,
    inner: 0x4b5563,
    face: 0xf9fafb,
};

pub fn palette(theme: Theme) -> &'static Palette {
    match theme {
        Theme::Green => &GREEN,
        Theme::Ocean => &OCEAN,
        Theme::Amber => &AMBER,
        Theme::Rose => &ROSE,
        Theme::Violet => &VIOLET,
        Theme::Mono => &MONO,
    }
}
