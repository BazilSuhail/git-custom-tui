//! gct: commit with a chosen author date and time, from a terminal UI or from flags.

mod accounts;
mod app;
mod cli;
mod commit;
mod config;
mod git;
mod model;
mod screens;
mod tui;
mod utils;

fn main() {
    // Restore the terminal before the panic message prints, so it is not lost on the alternate screen.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tui::screen::restore();
        default_hook(info);
    }));

    match cli::run() {
        Ok(summary) => {
            for line in summary {
                println!("{line}");
            }
        }
        Err(error) if tui::input::is_cancel(&error) => {
            println!("Cancelled.");
            std::process::exit(130);
        }
        Err(error) => {
            eprintln!("Error: {error:#}");
            std::process::exit(1);
        }
    }
}
