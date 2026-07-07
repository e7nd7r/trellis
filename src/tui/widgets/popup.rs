use ratatui::{
    Frame,
    layout::{Alignment, Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    text::Text,
    widgets::{Block, Borders, Clear, Paragraph, Wrap},
};

/// A centered popup widget
pub struct Popup<'a> {
    title: &'a str,
    content: Text<'a>,
    width_percent: u16,
    height_percent: u16,
}

impl<'a> Popup<'a> {
    pub fn new(title: &'a str, content: Text<'a>) -> Self {
        Self {
            title,
            content,
            width_percent: 60,
            height_percent: 60,
        }
    }

    pub fn width_percent(mut self, percent: u16) -> Self {
        self.width_percent = percent;
        self
    }

    pub fn height_percent(mut self, percent: u16) -> Self {
        self.height_percent = percent;
        self
    }

    /// Render the popup centered on the screen
    pub fn render(&self, frame: &mut Frame, area: Rect) {
        let popup_area = centered_rect(self.width_percent, self.height_percent, area);

        // Clear the area first
        frame.render_widget(Clear, popup_area);

        let block = Block::default()
            .title(self.title)
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan));

        let paragraph = Paragraph::new(self.content.clone())
            .block(block)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: true });

        frame.render_widget(paragraph, popup_area);
    }
}

/// Helper function to create a centered rectangle
fn centered_rect(width_percent: u16, height_percent: u16, area: Rect) -> Rect {
    let popup_layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - height_percent) / 2),
            Constraint::Percentage(height_percent),
            Constraint::Percentage((100 - height_percent) / 2),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - width_percent) / 2),
            Constraint::Percentage(width_percent),
            Constraint::Percentage((100 - width_percent) / 2),
        ])
        .split(popup_layout[1])[1]
}
