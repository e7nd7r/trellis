#[cfg(all(debug_assertions, feature = "debug-tui"))]
use color_eyre::Result;
#[cfg(all(debug_assertions, feature = "debug-tui"))]
use ratatui::{Frame, layout::Rect};

#[cfg(all(debug_assertions, feature = "debug-tui"))]
use crate::tui::{component::Component, event::Event};

/// Logger component that displays tui-logger output
#[cfg(all(debug_assertions, feature = "debug-tui"))]
pub struct LoggerComponent;

#[cfg(all(debug_assertions, feature = "debug-tui"))]
impl LoggerComponent {
    pub fn new() -> Self {
        Self
    }
}

#[cfg(all(debug_assertions, feature = "debug-tui"))]
impl Component for LoggerComponent {
    fn handle_event(&mut self, event: Event) -> Result<Option<Event>> {
        // Pass through quit and back events, consume everything else
        match event {
            Event::Quit | Event::Back => Ok(Some(event)),
            _ => Ok(None),
        }
    }

    fn render(&mut self, frame: &mut Frame, area: Rect) {
        // Create the smart widget on each render
        let widget = tui_logger::TuiLoggerSmartWidget::default();
        frame.render_widget(widget, area);
    }
}

#[cfg(all(debug_assertions, feature = "debug-tui"))]
impl Default for LoggerComponent {
    fn default() -> Self {
        Self::new()
    }
}
