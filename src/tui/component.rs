use color_eyre::Result;
use ratatui::{Frame, layout::Rect};

use super::event::Event;

/// Trait for all TUI components
pub trait Component {
    /// Handle an event and return the next event to process (if any)
    fn handle_event(&mut self, event: Event) -> Result<Option<Event>>;

    /// Render the component to the frame
    fn render(&mut self, frame: &mut Frame, area: Rect);

    /// Update component state (called on each tick)
    fn update(&mut self) -> Result<()> {
        Ok(())
    }

    /// Check if the component should receive focus
    #[allow(dead_code)]
    fn can_focus(&self) -> bool {
        true
    }

    /// Called when component gains focus
    #[allow(dead_code)]
    fn on_focus(&mut self) {}

    /// Called when component loses focus
    #[allow(dead_code)]
    fn on_blur(&mut self) {}
}
