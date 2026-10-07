use crate::tui::mascot::{self, Look, Mood};
use anyhow::{Context, Result};
use crossterm::{
    cursor,
    event::{DisableMouseCapture, EnableMouseCapture},
    execute, queue,
    style::{Color, Print, ResetColor, SetForegroundColor},
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    io::{stdout, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock,
    },
    time::{Duration, Instant},
};

/// Length of one animation step. The input loop wakes this often, so animations advance while idle.
pub const TICK: Duration = Duration::from_millis(250);

/// Animation step counter, advanced every `TICK` since the first draw.
fn tick() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    let elapsed = START.get_or_init(Instant::now).elapsed();
    (elapsed.as_millis() / TICK.as_millis()) as u64
}

const PANEL_MIN_WIDTH: u16 = 48;
const PANEL_MIN_HEIGHT: u16 = 12;
/// Rows that are not header or body: borders, header divider, footer divider and footer.
const CHROME_ROWS: u16 = 5;

/// Columns around the panel center where the mascot keeps the center frame.
const DEAD_ZONE: i32 = 6;

static MOOD: Mutex<Mood> = Mutex::new(Mood::Idle);
static LOOK: Mutex<Look> = Mutex::new(Look::Center);
static SUBTITLE: AtomicBool = AtomicBool::new(true);

/// Shows or hides the header subtitle (the main menu hides it).
pub fn set_subtitle(show: bool) {
    SUBTITLE.store(show, Ordering::Relaxed);
}

/// Black text on the mascot's green, for key facts on the main menu.
pub fn tag(message: impl AsRef<str>) -> String {
    format!(
        "[30;48;2;{};{};{}m {} [0m",
        0x10,
        0xb9,
        0x81,
        message.as_ref()
    )
}

/// Sets the mascot face used by the following frames.
pub fn set_mood(mood: Mood) {
    if let Ok(mut current) = MOOD.lock() {
        *current = mood;
    }
}

fn mood() -> Mood {
    MOOD.lock().map_or(Mood::Idle, |current| *current)
}

fn look() -> Look {
    LOOK.lock().map_or(Look::Center, |current| *current)
}

/// Turns the mascot toward the pointer. Returns true only when the frame changes,
/// so small moves inside the dead zone do not force a redraw.
pub fn track_pointer(column: u16) -> bool {
    let (columns, rows) = terminal::size().unwrap_or((100, 30));
    if !mascot::fits(columns, rows) {
        return false;
    }
    let (left, _, width, _) = panel(columns, rows);
    let offset = column as i32 - (left + width / 2) as i32;
    let target = if offset < -DEAD_ZONE {
        Look::Left
    } else if offset > DEAD_ZONE {
        Look::Right
    } else {
        Look::Center
    };
    match LOOK.lock() {
        Ok(mut current) if *current != target => {
            *current = target;
            true
        }
        _ => false,
    }
}

fn panel(columns: u16, rows: u16) -> (u16, u16, u16, u16) {
    // Fill the terminal, leaving a two-column margin on each side.
    let width = columns.saturating_sub(4).max(PANEL_MIN_WIDTH);
    let height = rows.saturating_sub(2).max(PANEL_MIN_HEIGHT);
    let left = columns.saturating_sub(width) / 2;
    (left, 1, width, height)
}

fn border(width: u16, left: &str, fill: &str, right: &str) -> String {
    format!(
        "{left}{fill}{right}",
        fill = fill.repeat(width.saturating_sub(2) as usize)
    )
}

fn visible_width(value: &str) -> usize {
    let mut visible = 0;
    let mut escape = false;
    for character in value.chars() {
        if escape {
            escape = character != 'm';
        } else if character == '\x1b' {
            escape = true;
        } else {
            visible += 1;
        }
    }
    visible
}

/// Cuts `value` to `columns` visible characters and keeps its color codes intact.
fn fit(value: &str, columns: usize) -> String {
    let mut out = String::new();
    let mut visible = 0;
    let mut escape = false;
    for character in value.chars() {
        if escape {
            out.push(character);
            escape = character != 'm';
        } else if character == '\x1b' {
            out.push(character);
            escape = true;
        } else {
            if visible == columns {
                out.push_str("\x1b[0m");
                break;
            }
            out.push(character);
            visible += 1;
        }
    }
    out
}

/// Fits one line inside the frame: two spaces of margin on each side, padded to `inner`.
fn pad(value: &str, inner: u16) -> String {
    let text_width = inner.saturating_sub(4) as usize;
    let shown = fit(value, text_width);
    let spare = text_width.saturating_sub(visible_width(&shown));
    format!("  {shown}{}  ", " ".repeat(spare))
}

/// Puts `text` at `offset` columns inside a `text_area`-wide row.
fn place(text: &str, offset: usize, text_area: usize) -> String {
    let spare = text_area.saturating_sub(offset + visible_width(text));
    format!("{}{text}{}", " ".repeat(offset), " ".repeat(spare))
}

/// Centered title, then the mascot centered below it when the terminal is big enough.
fn header(columns: u16, rows: u16, text_area: usize) -> Vec<String> {
    let mood = mood();
    let tick = tick();

    let mut info = vec!["\x1b[1m◆  GCT  ·  GIT COMMIT CONTROL  ◆\x1b[0m".to_string()];
    if SUBTITLE.load(Ordering::Relaxed) {
        info.push(muted("Fast, dated commits from your terminal"));
    }
    let mut lines: Vec<String> = info
        .iter()
        .map(|text| {
            let offset = text_area.saturating_sub(visible_width(text)) / 2;
            place(text, offset, text_area)
        })
        .collect();
    if mascot::fits(columns, rows) {
        let offset = text_area.saturating_sub(mascot::WIDTH) / 2;
        lines.extend(
            mascot::frame(look(), mood, tick)
                .iter()
                .map(|row| place(&shade(row), offset, text_area)),
        );
        let status = format!("{}{}\x1b[0m", rgb(MID_HEX), status_text(mood, tick));
        let offset = text_area.saturating_sub(visible_width(&status)) / 2;
        lines.push(place(&status, offset, text_area));
    }
    lines
}

/// Hex colors for the mascot gradient, from the rim inward, plus the eyes and nose.
const RIM_HEX: u32 = 0x6ee7b7;
const MID_HEX: u32 = 0x10b981;
const INNER_HEX: u32 = 0x059669;
const FACE_HEX: u32 = 0xa7f3d0;

/// Frame and divider color, the same green as the mascot's middle ring.
const FRAME: Color = Color::Rgb {
    r: 0x10,
    g: 0xb9,
    b: 0x81,
};

/// 24-bit foreground escape for a `0xRRGGBB` color.
fn rgb(hex: u32) -> String {
    format!(
        "\x1b[38;2;{};{};{}m",
        hex >> 16 & 0xff,
        hex >> 8 & 0xff,
        hex & 0xff
    )
}

/// Colors each mascot character: `@` rim, `$` middle, `.` inner, eyes and nose bright.
fn shade(row: &str) -> String {
    row.chars()
        .map(|ch| match ch {
            ' ' => " ".to_string(),
            '@' => format!("{}{ch}\x1b[0m", rgb(RIM_HEX)),
            '$' => format!("{}{ch}\x1b[0m", rgb(MID_HEX)),
            '.' => format!("{}{ch}\x1b[0m", rgb(INNER_HEX)),
            '^' | '?' | 'x' | 'o' | 'v' => format!("\x1b[1m{}{ch}\x1b[0m", rgb(FACE_HEX)),
            _ => format!("{}{ch}\x1b[0m", rgb(MID_HEX)),
        })
        .collect()
}

/// ASCII spinner for the Thinking status.
const SPINNER: [char; 4] = ['|', '/', '-', '\\'];

fn status_text(mood: Mood, tick: u64) -> String {
    match mood {
        Mood::Idle => "ready when you are".into(),
        Mood::Thinking => format!(
            "{} working on it...",
            SPINNER[tick as usize % SPINNER.len()]
        ),
        Mood::Happy => "all done!".into(),
        Mood::Error => "something went wrong".into(),
    }
}

fn frame_row(out: &mut impl Write, left: u16, row: u16, inner: u16, text: &str) -> Result<()> {
    queue!(
        out,
        cursor::MoveTo(left, row),
        SetForegroundColor(FRAME),
        Print("│"),
        ResetColor,
        Print(pad(text, inner)),
        SetForegroundColor(FRAME),
        Print("│"),
    )?;
    Ok(())
}

fn divider(out: &mut impl Write, left: u16, row: u16, width: u16) -> Result<()> {
    queue!(
        out,
        cursor::MoveTo(left, row),
        SetForegroundColor(FRAME),
        Print(border(width, "├", "─", "┤")),
    )?;
    Ok(())
}

/// Panel geometry for the current terminal size, shared by `draw` and `body_rows`.
struct Layout {
    left: u16,
    top: u16,
    width: u16,
    height: u16,
    inner: u16,
    header: Vec<String>,
    body_top: u16,
    body_rows: u16,
}

fn layout() -> Layout {
    let (columns, rows) = terminal::size().unwrap_or((100, 30));
    let (left, top, width, height) = panel(columns, rows);
    let inner = width - 2;
    let header = header(columns, rows, inner.saturating_sub(4) as usize);
    let header_rows = header.len() as u16;
    let body_top = top + header_rows + 2;
    let body_rows = height.saturating_sub(header_rows + CHROME_ROWS);
    Layout {
        left,
        top,
        width,
        height,
        inner,
        header,
        body_top,
        body_rows,
    }
}

/// Number of body rows `draw` shows at the current terminal size.
pub fn body_rows() -> usize {
    layout().body_rows as usize
}

/// Body line index under terminal row `row`, or None outside the body.
pub fn body_line(row: u16) -> Option<usize> {
    let Layout {
        body_top,
        body_rows,
        ..
    } = layout();
    (body_top..body_top + body_rows)
        .contains(&row)
        .then(|| (row - body_top) as usize)
}

/// Draws the panel: mascot header, body lines, footer hints, and an optional cursor.
/// `cursor` is (row, column) inside the body.
pub fn draw(body: &[String], footer: &str, cursor: Option<(u16, u16)>) -> Result<()> {
    let Layout {
        left,
        top,
        width,
        height,
        inner,
        header,
        body_top,
        body_rows,
    } = layout();
    let header_rows = header.len() as u16;
    let footer_divider = body_top + body_rows;

    let mut out = stdout();
    queue!(out, terminal::BeginSynchronizedUpdate, cursor::Hide)?;
    for row in 0..top + height {
        queue!(out, cursor::MoveTo(0, row), Clear(ClearType::CurrentLine))?;
    }
    queue!(
        out,
        cursor::MoveTo(left, top),
        SetForegroundColor(FRAME),
        Print(border(width, "╭", "─", "╮")),
    )?;
    for (index, line) in header.iter().enumerate() {
        frame_row(&mut out, left, top + 1 + index as u16, inner, line)?;
    }
    divider(&mut out, left, top + header_rows + 1, width)?;
    for row in 0..body_rows {
        let line = body.get(row as usize).map_or("", String::as_str);
        frame_row(&mut out, left, body_top + row, inner, line)?;
    }
    divider(&mut out, left, footer_divider, width)?;
    frame_row(&mut out, left, footer_divider + 1, inner, &muted(footer))?;
    queue!(
        out,
        cursor::MoveTo(left, top + height - 1),
        SetForegroundColor(FRAME),
        Print(border(width, "╰", "─", "╯")),
        ResetColor,
    )?;
    match cursor {
        Some((row, column)) => queue!(
            out,
            cursor::MoveTo(left + 3 + column, body_top + row),
            cursor::Show,
            terminal::EndSynchronizedUpdate,
        )?,
        None => queue!(out, cursor::Hide, terminal::EndSynchronizedUpdate)?,
    }
    out.flush()?;
    Ok(())
}

pub struct Guard;

impl Guard {
    pub fn enter() -> Result<Self> {
        resume()?;
        Ok(Self)
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        restore();
    }
}

/// Leaves raw mode and the alternate screen. Safe to call more than once.
pub fn restore() {
    let _ = terminal::disable_raw_mode();
    let _ = execute!(
        stdout(),
        DisableMouseCapture,
        cursor::Show,
        LeaveAlternateScreen,
        ResetColor
    );
}

/// Hands the terminal back to the shell, for example while an external editor runs.
pub fn suspend() {
    restore();
}

pub fn resume() -> Result<()> {
    terminal::enable_raw_mode().context("could not enable terminal raw mode")?;
    let result = execute!(
        stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        Clear(ClearType::All),
        cursor::Hide
    )
    .context("could not enter terminal UI");
    // Raw mode is already on, and no Guard exists yet to turn it off, so undo it here.
    if result.is_err() {
        restore();
    }
    result
}

/// Every text color is a green shade, so the screen stays in one hue.
const MUTED_HEX: u32 = 0x3a9d74;
const ACCENT_HEX: u32 = 0x6ee7b7;
const WARNING_HEX: u32 = 0xa7f3d0;
const DANGER_HEX: u32 = 0x34d399;

fn paint(bold: bool, hex: u32, message: impl AsRef<str>) -> String {
    let weight = if bold { "\x1b[1m" } else { "" };
    format!("{weight}{}{}\x1b[0m", rgb(hex), message.as_ref())
}

pub fn muted(message: impl AsRef<str>) -> String {
    paint(false, MUTED_HEX, message)
}

pub fn accent(message: impl AsRef<str>) -> String {
    paint(false, ACCENT_HEX, message)
}

pub fn success(message: impl AsRef<str>) -> String {
    paint(false, MID_HEX, message)
}

pub fn warning(message: impl AsRef<str>) -> String {
    paint(true, WARNING_HEX, message)
}

pub fn danger(message: impl AsRef<str>) -> String {
    paint(true, DANGER_HEX, message)
}

/// Active item: near-black bold text on the mascot's bright green (about 7:1 contrast).
pub fn selected(message: impl AsRef<str>) -> String {
    format!(
        "\x1b[1;38;2;8;22;16;48;2;16;185;129m{}\x1b[0m",
        message.as_ref()
    )
}
