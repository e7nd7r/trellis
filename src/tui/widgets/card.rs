use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Paragraph},
};

use crate::dto::Card;

/// A widget for rendering a Trello card
pub struct CardWidget<'a> {
    card: &'a Card,
}

impl<'a> CardWidget<'a> {
    pub fn new(card: &'a Card) -> Self {
        Self { card }
    }

    /// Render the card widget in the given area
    pub fn render(&self, frame: &mut Frame, area: Rect) {
        // Build label line for top title
        let label_line = self.build_label_line();

        // Build badge line for bottom border (aligned right)
        let mut badge_line = self.build_badge_line();
        badge_line.alignment = Some(ratatui::layout::Alignment::Right);

        // Main card block with rounded borders, labels at top, badges at bottom
        let card_block = Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(Style::default().fg(Color::DarkGray))
            .title_top(label_line)
            .title_bottom(badge_line);

        // Render the title (card name) in the entire content area
        let title = Paragraph::new(self.card.name.as_str())
            .style(Style::default().fg(Color::White))
            .wrap(ratatui::widgets::Wrap { trim: false })
            .block(card_block);

        frame.render_widget(title, area);
    }

    fn build_label_line(&self) -> Line<'a> {
        if self.card.labels.is_empty() {
            return Line::from("");
        }

        // Show up to 4 labels as small rounded colored pills
        let mut label_spans = Vec::new();
        label_spans.push(Span::raw("Labels: "));

        for label in self.card.labels.iter().take(4) {
            let color = self.parse_label_color(&label.color);

            // Create rounded label pill using ASCII characters
            label_spans.push(Span::styled("󰌕", Style::default().fg(color)));
        }
        label_spans.push(Span::raw(" ")); // Right padding

        Line::from(label_spans)
    }

    fn build_badge_line(&self) -> Line<'a> {
        let badges = self.card.badges.as_ref();

        let mut badge_spans = Vec::new();

        // Due date badge with nerd font icon
        if let Some(badges) = badges {
            // Description badge with nerd font icon
            if badges.description.unwrap_or(false) {
                badge_spans.push(Span::styled("", Style::default().fg(Color::Gray))); // Document icon
                badge_spans.push(Span::raw(" 󰦪 "));
            }

            if let Some(due) = &badges.due {
                let due_color = if badges.due_complete.unwrap_or(false) {
                    Color::Green
                } else {
                    Color::Red
                };

                badge_spans.push(Span::styled("", Style::default().fg(due_color))); // Clock icon
                badge_spans.push(Span::raw(" "));
                badge_spans.push(Span::styled(
                    self.format_due_date(due),
                    Style::default().fg(due_color),
                ));
                badge_spans.push(Span::raw(" "));
            }

            // Checklist badge with nerd font icon
            if let Some(check_items) = badges.check_items
                && check_items > 0
            {
                let checked = badges.check_items_checked.unwrap_or(0);
                let all_complete = checked == check_items;
                let checklist_color = if all_complete {
                    Color::Green
                } else {
                    Color::Gray
                };

                badge_spans.push(Span::styled("", Style::default().fg(checklist_color))); // Checklist icon
                badge_spans.push(Span::raw("󰱒 "));
                badge_spans.push(Span::styled(
                    format!("{}/{}", checked, check_items),
                    Style::default().fg(checklist_color),
                ));
                badge_spans.push(Span::raw(" "));
            }

            // Comments badge with nerd font icon
            if let Some(comments) = badges.comments
                && comments > 0
            {
                badge_spans.push(Span::styled("", Style::default().fg(Color::Gray))); // Comment icon
                badge_spans.push(Span::raw(" "));
                badge_spans.push(Span::styled(
                    comments.to_string(),
                    Style::default().fg(Color::Gray),
                ));
                badge_spans.push(Span::raw(" "));
            }

            // Attachments badge with nerd font icon
            if let Some(attachments) = badges.attachments
                && attachments > 0
            {
                badge_spans.push(Span::styled("", Style::default().fg(Color::Gray))); // Paperclip icon
                badge_spans.push(Span::raw("󰁦 "));
                badge_spans.push(Span::styled(
                    attachments.to_string(),
                    Style::default().fg(Color::Gray),
                ));
            }
        }

        Line::from(badge_spans)
    }

    fn parse_label_color(&self, color: &Option<String>) -> Color {
        match color.as_deref() {
            Some("yellow") => Color::Yellow,
            Some("red") => Color::Red,
            Some("blue") => Color::Blue,
            Some("green") => Color::Green,
            Some("orange") => Color::Rgb(255, 165, 0),
            Some("purple") => Color::Magenta,
            Some("pink") => Color::LightMagenta,
            Some("lime") => Color::LightGreen,
            Some("sky") => Color::LightCyan,
            Some("black") => Color::DarkGray,
            _ => Color::Gray,
        }
    }

    fn format_due_date(&self, due: &str) -> String {
        // Parse ISO date and format as "MMM DD"
        // For now, just show the first 10 characters (YYYY-MM-DD)
        // You could use chrono for better date parsing if needed
        if due.len() >= 10 {
            let parts: Vec<&str> = due[0..10].split('-').collect();
            if parts.len() == 3 {
                let month = match parts[1] {
                    "01" => "Jan",
                    "02" => "Feb",
                    "03" => "Mar",
                    "04" => "Apr",
                    "05" => "May",
                    "06" => "Jun",
                    "07" => "Jul",
                    "08" => "Aug",
                    "09" => "Sep",
                    "10" => "Oct",
                    "11" => "Nov",
                    "12" => "Dec",
                    _ => parts[1],
                };
                return format!("{} {}", month, parts[2]);
            }
        }
        due.to_string()
    }
}
