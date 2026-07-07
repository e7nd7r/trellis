mod app;
mod component;
mod components;
mod event;
mod event_handler;
mod page;
mod state;
mod widgets;

use std::io::stdout;

use color_eyre::Result;
use crossterm::{
    ExecutableCommand,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{Terminal, backend::CrosstermBackend};

use crate::config::AppConfig;
use app::App;
use event_handler::EventHandler;

/// Main entry point for the TUI
pub async fn handle_tui(config: &AppConfig) -> Result<()> {
    // Initialize tui-logger in debug builds
    #[cfg(all(debug_assertions, feature = "debug-tui"))]
    {
        tui_logger::init_logger(log::LevelFilter::Debug).unwrap();
        tui_logger::set_default_level(log::LevelFilter::Debug);
        log::info!("Debug logging enabled");
    }

    let mut terminal = init_terminal()?;
    let result = run(&mut terminal, config).await;
    restore_terminal()?;
    result
}

/// Initialize the terminal
fn init_terminal() -> Result<Terminal<CrosstermBackend<std::io::Stdout>>> {
    enable_raw_mode()?;
    stdout().execute(EnterAlternateScreen)?;
    let terminal = Terminal::new(CrosstermBackend::new(stdout()))?;
    Ok(terminal)
}

/// Restore the terminal to its original state
fn restore_terminal() -> Result<()> {
    disable_raw_mode()?;
    stdout().execute(LeaveAlternateScreen)?;
    Ok(())
}

/// Main event loop
async fn run(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    config: &AppConfig,
) -> Result<()> {
    // Create event handler with channels
    let (event_handler, mut event_receiver, event_sender) = EventHandler::new();

    // Spawn event handler in a blocking thread (it uses blocking I/O)
    let event_handle = std::thread::spawn(move || event_handler.run());

    // Create app with event sender and config
    let mut app = App::new(event_sender.clone(), config)?;

    // Main render loop
    loop {
        // Render the UI
        terminal.draw(|frame| {
            app.render(frame);
        })?;

        // Try to receive events from the event handler (non-blocking)
        while let Some(event) = event_receiver.try_recv() {
            app.handle_event(event)?;
        }

        // Update app state
        app.update()?;

        // Check if we should quit
        if app.should_quit() {
            // Stop the event handler
            let _ = event_sender.stop();
            break;
        }

        // Small sleep to prevent busy-waiting
        tokio::time::sleep(tokio::time::Duration::from_millis(16)).await; // ~60 FPS
    }

    // Wait for event handler to finish
    let _ = event_handle.join();

    Ok(())
}
