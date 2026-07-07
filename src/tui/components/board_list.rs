use color_eyre::Result;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, Borders, List, ListItem, ListState, Paragraph},
};
use throbber_widgets_tui::ThrobberState;

use crate::{
    dto::Board,
    trello::{self, TrelloClient},
    tui::{component::Component, event::Event, event_handler::EventSender},
};

/// Component for displaying a list of boards
pub struct BoardListComponent {
    boards: Vec<Board>,
    state: ListState,
    workspace_name: String,
    workspace_id: Option<String>,
    client: TrelloClient,
    event_sender: EventSender,
    throbber_state: ThrobberState,
    loading: bool,
}

impl BoardListComponent {
    pub fn new(client: TrelloClient, event_sender: EventSender) -> Self {
        Self {
            boards: vec![],
            state: ListState::default(),
            workspace_name: String::new(),
            workspace_id: None,
            client,
            event_sender,
            throbber_state: ThrobberState::default(),
            loading: false,
        }
    }

    pub fn set_workspace(&mut self, workspace_name: String, workspace_id: String) {
        self.workspace_name = workspace_name;
        self.workspace_id = Some(workspace_id.clone());
        self.loading = true;
        self.boards.clear();
        self.state.select(None);

        // Trigger loading boards
        self.load_boards(workspace_id);
    }

    fn load_boards(&self, workspace_id: String) {
        let client = self.client.clone();
        let event_sender = self.event_sender.clone();

        tokio::spawn(async move {
            match trello::get_boards(&client, &workspace_id).await {
                Ok(boards) => {
                    log::info!(
                        "Loaded {} boards for workspace {}",
                        boards.len(),
                        workspace_id
                    );
                    let _ = event_sender.send(Event::BoardsLoaded(boards));
                }
                Err(e) => {
                    log::error!(
                        "Failed to load boards for workspace {}: {}",
                        workspace_id,
                        e
                    );
                }
            }
        });
    }

    #[allow(dead_code)]
    pub fn selected_board(&self) -> Option<&Board> {
        self.state.selected().and_then(|i| self.boards.get(i))
    }

    fn next(&mut self) {
        let i = match self.state.selected() {
            Some(i) => {
                if i >= self.boards.len() - 1 {
                    0
                } else {
                    i + 1
                }
            }
            None => 0,
        };
        self.state.select(Some(i));
    }

    fn previous(&mut self) {
        let i = match self.state.selected() {
            Some(i) => {
                if i == 0 {
                    self.boards.len() - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.state.select(Some(i));
    }
}

impl Component for BoardListComponent {
    fn handle_event(&mut self, event: Event) -> Result<Option<Event>> {
        match event {
            Event::Next => {
                self.next();
                Ok(None)
            }
            Event::Previous => {
                self.previous();
                Ok(None)
            }
            Event::Select => {
                // Navigate to board detail page
                if let Some(board) = self.selected_board() {
                    return Ok(Some(Event::OpenBoard(board.clone())));
                }
                Ok(None)
            }
            Event::BoardsLoaded(boards) => {
                self.boards = boards;
                self.loading = false;
                // Select first board
                if !self.boards.is_empty() {
                    self.state.select(Some(0));
                }
                Ok(None)
            }
            // Pass through other events
            _ => Ok(Some(event)),
        }
    }

    fn update(&mut self) -> Result<()> {
        if self.loading {
            self.throbber_state.calc_next();
        }
        Ok(())
    }

    fn render(&mut self, frame: &mut Frame, area: Rect) {
        self.render_with_focus(frame, area, false);
    }
}

impl BoardListComponent {
    pub fn render_with_focus(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        use throbber_widgets_tui::Throbber;

        let border_color = if focused { Color::Green } else { Color::Cyan };

        // Create title with throbber if loading
        let title = if self.loading {
            let throbber = Throbber::default();
            let symbol = throbber.to_symbol_span(&self.throbber_state);
            let base_title = if focused {
                format!("Boards - {} (focused) ", self.workspace_name)
            } else {
                format!("Boards - {} ", self.workspace_name)
            };
            Line::from(vec![base_title.into(), symbol, " Loading...".into()])
        } else {
            let title_text = if focused {
                format!("Boards - {} (focused)", self.workspace_name)
            } else {
                format!("Boards - {}", self.workspace_name)
            };
            Line::from(title_text)
        };

        // If loading, show placeholder
        if self.loading {
            let throbber = Throbber::default();
            let symbol = throbber.to_symbol_span(&self.throbber_state);

            let placeholder = Paragraph::new(Line::from(vec![
                "  ".into(),
                symbol,
                " Loading boards...".into(),
            ]))
            .block(
                Block::default()
                    .title(title)
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(border_color)),
            )
            .style(Style::default().fg(Color::DarkGray));

            frame.render_widget(placeholder, area);
        } else {
            let items: Vec<ListItem> = self
                .boards
                .iter()
                .map(|b| ListItem::new(Line::from(b.name.as_str())))
                .collect();

            let list = List::new(items)
                .block(
                    Block::default()
                        .title(title)
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(border_color)),
                )
                .highlight_style(
                    Style::default()
                        .fg(Color::Black)
                        .bg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                )
                .highlight_symbol(">> ");

            frame.render_stateful_widget(list, area, &mut self.state);
        }
    }
}
