use anyhow::Result;

use crate::{screens::viewer, tui::screen};

/// Keys for every screen, shown from Settings. Kept as plain text so it reads well in any terminal.
const HELP: &[&str] = &[
    "SETTINGS",
    "  Up/Down or W/S    move          Enter    open row or toggle startup screen",
    "  Esc or Q          quit          Ctrl+C   quit",
    "",
    "COMMIT MENU",
    "  Up/Down or W/S    move          Enter    open the selected row",
    "  Esc or Q          back to Settings",
    "  Date, time        mask: digits type, arrows move, Enter saves, Esc cancels",
    "  Branch            picker of local branches, or type a name",
    "  Message           Enter adds a line, Ctrl+S saves; the editor row opens $VISUAL or $EDITOR",
    "  Presets           A saves branch and message, Enter applies, D deletes",
    "  Diff              what the next commit includes: changes against HEAD, then untracked files",
    "  Undo              undoes the last commit if it is not pushed; changes stay staged",
    "  Finalize          shows a summary, then commits and optionally pushes",
    "",
    "SETTINGS EXTRAS",
    "  Theme                   cycles the colour theme: Matcha, Sora, Kitsune, Sakura, Shinobi, Kage",
    "  About and diagnostics   versions, paths, identity, accounts and presets, read-only",
    "  Reset saved values      deletes accounts, presets and last values after a confirm",
    "",
    "ACCOUNTS",
    "  Enter or Space set active   A add   E edit   D delete   L sign in   R refresh",
    "  Esc or Q goes back. Deleting an active account switches git back to the global identity.",
    "",
    "HISTORY",
    "  Tab switches between the commits and remote branches tabs",
    "",
    "MOUSE",
    "  A left click on a commit menu row selects it; a click on the header's working-tree line opens it",
    "",
    "CONFIRMATIONS",
    "  Y yes   N no   Enter takes the default   Ctrl+C quits",
    "",
    "Read-only screens (working tree, diff, history, help, about) scroll with Up/Down, PgUp/PgDn, Home and End.",
    "Pickers (settings, branch, presets, accounts) move with Up/Down or W/S.",
];

/// Shows the key guide until the user leaves it.
pub fn help_screen() -> Result<()> {
    let rows: Vec<String> = HELP.iter().map(|line| (*line).to_string()).collect();
    viewer::scroll(screen::accent("HELP"), &rows)
}
