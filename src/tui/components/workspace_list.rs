use color_eyre::Result;
use ratatui::{
    Frame,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::Line,
    widgets::{Block, Borders, List, ListItem, ListState},
};
use throbber_widgets_tui::ThrobberState;

use crate::{
    dto::Workspace,
    trello::{self, TrelloClient},
    tui::{component::Component, event::Event, event_handler::EventSender},
};

/// Component for displaying a list of workspaces
pub struct WorkspaceListComponent {
    workspaces: Vec<Workspace>,
    state: ListState,
    client: TrelloClient,
    event_sender: EventSender,
    throbber_state: ThrobberState,
    loading: bool,
}

impl WorkspaceListComponent {
    pub fn new(client: TrelloClient, event_sender: EventSender) -> Self {
        let component = Self {
            workspaces: vec![],
            state: ListState::default(),
            client,
            event_sender,
            throbber_state: ThrobberState::default(),
            loading: true,
        };

        // Trigger loading workspaces
        component.load_workspaces();

        component
    }

    pub fn selected_workspace(&self) -> Option<String> {
        self.state
            .selected()
            .and_then(|i| self.workspaces.get(i).map(|w| w.display_name.clone()))
    }

    pub fn selected_workspace_id(&self) -> Option<String> {
        self.state
            .selected()
            .and_then(|i| self.workspaces.get(i).map(|w| w.id.clone()))
    }

    fn load_workspaces(&self) {
        let client = self.client.clone();
        let event_sender = self.event_sender.clone();

        tokio::spawn(async move {
            match trello::get_workspaces(&client).await {
                Ok(workspaces) => {
                    // Send workspaces loaded event
                    log::info!("Loaded {} workspaces", workspaces.len());
                    let _ = event_sender.send(Event::WorkspacesLoaded(workspaces));
                }
                Err(e) => {
                    log::error!("Failed to load workspaces: {}", e);
                }
            }
        });
    }

    fn next(&mut self) {
        let i = match self.state.selected() {
            Some(i) => {
                if i >= self.workspaces.len() - 1 {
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
                    self.workspaces.len() - 1
                } else {
                    i - 1
                }
            }
            None => 0,
        };
        self.state.select(Some(i));
    }
}

impl Component for WorkspaceListComponent {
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
            Event::WorkspacesLoaded(workspaces) => {
                self.workspaces = workspaces;
                self.loading = false;
                // Select first workspace
                if !self.workspaces.is_empty() {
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

impl WorkspaceListComponent {
    pub fn render_with_focus(&mut self, frame: &mut Frame, area: Rect, focused: bool) {
        use throbber_widgets_tui::Throbber;

        let items: Vec<ListItem> = self
            .workspaces
            .iter()
            .map(|w| ListItem::new(Line::from(w.display_name.as_str())))
            .collect();

        let border_color = if focused { Color::Green } else { Color::Cyan };

        // Create title with throbber if loading
        let title = if self.loading {
            let throbber = Throbber::default();
            let symbol = throbber.to_symbol_span(&self.throbber_state);
            let base_title = if focused {
                "Workspaces (focused) "
            } else {
                "Workspaces "
            };
            Line::from(vec![base_title.into(), symbol, " Loading...".into()])
        } else {
            let title_text = if focused {
                "Workspaces (focused)"
            } else {
                "Workspaces"
            };
            Line::from(title_text)
        };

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
