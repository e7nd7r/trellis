use color_eyre::Result;
use ratatui::{
    layout::{Alignment, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
    Frame,
};

use crate::tui::{component::Component, event::Event};

/// Welcome screen component
pub struct WelcomeComponent {
    title: String,
}

impl WelcomeComponent {
    pub fn new() -> Self {
        Self {
            title: "Trello TUI".to_string(),
        }
    }
}

impl Component for WelcomeComponent {
    fn handle_event(&mut self, event: Event) -> Result<Option<Event>> {
        // Pass through quit events, consume everything else
        match event {
            Event::Quit => Ok(Some(Event::Quit)),
            _ => Ok(None),
        }
    }

    fn render(&mut self, frame: &mut Frame, area: Rect) {
        let block = Block::default()
            .title(self.title.as_str())
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan));

        let mut text = vec![
            Line::from(""),
            Line::from(Span::styled(
                "Welcome to Trello TUI!",
                Style::default().fg(Color::Green),
            )),
            Line::from(""),
            Line::from("Keyboard shortcuts:"),
            Line::from(""),
            Line::from(vec![
                Span::styled("  q", Style::default().fg(Color::Yellow)),
                Span::raw("         - Quit"),
            ]),
            Line::from(vec![
                Span::styled("  Esc", Style::default().fg(Color::Yellow)),
                Span::raw("       - Go back"),
            ]),
            Line::from(vec![
                Span::styled("  j/↓", Style::default().fg(Color::Yellow)),
                Span::raw("       - Navigate down"),
            ]),
            Line::from(vec![
                Span::styled("  k/↑", Style::default().fg(Color::Yellow)),
                Span::raw("       - Navigate up"),
            ]),
            Line::from(vec![
                Span::styled("  Enter", Style::default().fg(Color::Yellow)),
                Span::raw("     - Select"),
            ]),
            Line::from(vec![
                Span::styled("  h/←/Bksp", Style::default().fg(Color::Yellow)),
                Span::raw("  - Go back"),
            ]),
            Line::from(vec![
                Span::styled("  Ctrl+R", Style::default().fg(Color::Yellow)),
                Span::raw("    - Refresh"),
            ]),
        ];

        // Add debug logger shortcut in debug builds
        #[cfg(all(debug_assertions, feature = "debug-tui"))]
        {
            text.push(Line::from(vec![
                Span::styled("  d/D", Style::default().fg(Color::Yellow)),
                Span::raw("       - Debug logs"),
            ]));
        }

        text.push(Line::from(""));
        text.push(Line::from(Span::styled(
            "Press any key to continue...",
            Style::default().fg(Color::DarkGray),
        )));

        let paragraph = Paragraph::new(text)
            .block(block)
            .alignment(Alignment::Center);

        frame.render_widget(paragraph, area);
    }
}

impl Default for WelcomeComponent {
    fn default() -> Self {
        Self::new()
    }
}
