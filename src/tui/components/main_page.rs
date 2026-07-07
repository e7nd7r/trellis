use color_eyre::Result;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span, Text},
    widgets::{Block, Borders, Paragraph},
};

use crate::{
    trello::TrelloClient,
    tui::{component::Component, event::Event, event_handler::EventSender, widgets::Popup},
};

use super::{BoardListComponent, WorkspaceListComponent};

enum Focus {
    Workspaces,
    Boards,
}

/// Main page component with workspace and board lists
pub struct MainPageComponent {
    workspace_list: WorkspaceListComponent,
    board_list: BoardListComponent,
    focus: Focus,
    show_help: bool,
}

impl MainPageComponent {
    pub fn new(client: TrelloClient, event_sender: EventSender) -> Self {
        Self {
            workspace_list: WorkspaceListComponent::new(client.clone(), event_sender.clone()),
            board_list: BoardListComponent::new(client, event_sender),
            focus: Focus::Workspaces,
            show_help: false,
        }
    }

    fn toggle_help(&mut self) {
        self.show_help = !self.show_help;
    }
}

impl Component for MainPageComponent {
    fn handle_event(&mut self, event: Event) -> Result<Option<Event>> {
        // Handle help toggle
        if let Event::Key(key) = event
            && let crossterm::event::KeyCode::Char('?') = key.code
        {
            self.toggle_help();
            return Ok(None);
        }

        // If help is showing, any key closes it (except ?)
        if self.show_help {
            if !matches!(event, Event::Key(key) if matches!(key.code, crossterm::event::KeyCode::Char('?')))
            {
                self.show_help = false;
            }
            return Ok(None);
        }

        // Handle focus switching with h/l and left/right arrows
        if let Event::Key(key) = event {
            match key.code {
                crossterm::event::KeyCode::Char('h') | crossterm::event::KeyCode::Left => {
                    self.focus = Focus::Workspaces;
                    return Ok(None);
                }
                crossterm::event::KeyCode::Char('l') | crossterm::event::KeyCode::Right => {
                    self.focus = Focus::Boards;
                    return Ok(None);
                }
                _ => {}
            }
        }

        // Handle async events that should go to both components
        if matches!(event, Event::WorkspacesLoaded(_) | Event::BoardsLoaded(_)) {
            self.workspace_list.handle_event(event.clone())?;
            self.board_list.handle_event(event.clone())?;

            // Update board list when workspaces are loaded
            if matches!(event, Event::WorkspacesLoaded(_))
                && let (Some(workspace_name), Some(workspace_id)) = (
                    self.workspace_list.selected_workspace(),
                    self.workspace_list.selected_workspace_id(),
                )
            {
                self.board_list.set_workspace(workspace_name, workspace_id);
            }
            return Ok(None);
        }

        // Route navigation events to the focused component
        match self.focus {
            Focus::Workspaces => {
                let result = self.workspace_list.handle_event(event.clone())?;
                // Update board list when workspace selection changes
                if matches!(event, Event::Next | Event::Previous)
                    && let (Some(workspace_name), Some(workspace_id)) = (
                        self.workspace_list.selected_workspace(),
                        self.workspace_list.selected_workspace_id(),
                    )
                {
                    self.board_list.set_workspace(workspace_name, workspace_id);
                }
                Ok(result)
            }
            Focus::Boards => self.board_list.handle_event(event),
        }
    }

    fn update(&mut self) -> Result<()> {
        self.workspace_list.update()?;
        self.board_list.update()?;
        Ok(())
    }

    fn render(&mut self, frame: &mut Frame, area: Rect) {
        // Main layout: top bar + content + legend
        let main_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Top bar for current workspace
                Constraint::Min(0),    // Main content
                Constraint::Length(3), // Bottom legend
            ])
            .split(area);

        // Render top bar with current workspace
        let current_workspace = self
            .workspace_list
            .selected_workspace()
            .unwrap_or_else(|| "No workspace selected".to_string());

        let top_bar = Paragraph::new(Line::from(vec![
            Span::raw("Current Workspace: "),
            Span::styled(&current_workspace, Style::default().fg(Color::Cyan)),
        ]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::White)),
        );

        frame.render_widget(top_bar, main_chunks[0]);

        // Split content area into workspace list and board list
        let content_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([
                Constraint::Percentage(30), // Workspace list
                Constraint::Percentage(70), // Board list
            ])
            .split(main_chunks[1]);

        // Render workspace list with focus indicator
        let workspace_focused = matches!(self.focus, Focus::Workspaces);
        self.workspace_list
            .render_with_focus(frame, content_chunks[0], workspace_focused);

        // Render board list with focus indicator
        let board_focused = matches!(self.focus, Focus::Boards);
        self.board_list
            .render_with_focus(frame, content_chunks[1], board_focused);

        // Render bottom legend
        let legend = Paragraph::new(Line::from(vec![
            Span::styled("Press ", Style::default().fg(Color::DarkGray)),
            Span::styled("?", Style::default().fg(Color::Yellow)),
            Span::styled(" for help | ", Style::default().fg(Color::DarkGray)),
            Span::styled("h/l or ←/→", Style::default().fg(Color::Yellow)),
            Span::styled(" to switch panels | ", Style::default().fg(Color::DarkGray)),
            Span::styled("q", Style::default().fg(Color::Yellow)),
            Span::styled(" to quit", Style::default().fg(Color::DarkGray)),
        ]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::White)),
        );

        frame.render_widget(legend, main_chunks[2]);

        // Render help popup if showing
        if self.show_help {
            let help_text = Text::from(vec![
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
                    Span::styled("  ?", Style::default().fg(Color::Yellow)),
                    Span::raw("         - Toggle this help"),
                ]),
                Line::from(vec![
                    Span::styled("  h/l or ←/→", Style::default().fg(Color::Yellow)),
                    Span::raw(" - Switch panels (workspaces/boards)"),
                ]),
                Line::from(vec![
                    Span::styled("  j/↓", Style::default().fg(Color::Yellow)),
                    Span::raw("       - Navigate down in list"),
                ]),
                Line::from(vec![
                    Span::styled("  k/↑", Style::default().fg(Color::Yellow)),
                    Span::raw("       - Navigate up in list"),
                ]),
                Line::from(vec![
                    Span::styled("  Enter", Style::default().fg(Color::Yellow)),
                    Span::raw("     - Select"),
                ]),
                Line::from(vec![
                    Span::styled("  Esc", Style::default().fg(Color::Yellow)),
                    Span::raw("       - Go back"),
                ]),
                Line::from(vec![
                    Span::styled("  Ctrl+R", Style::default().fg(Color::Yellow)),
                    Span::raw("    - Refresh"),
                ]),
                #[cfg(all(debug_assertions, feature = "debug-tui"))]
                Line::from(vec![
                    Span::styled("  d/D", Style::default().fg(Color::Yellow)),
                    Span::raw("       - Debug logs"),
                ]),
                Line::from(""),
                Line::from(Span::styled(
                    "Press any key to continue...",
                    Style::default().fg(Color::DarkGray),
                )),
            ]);

            let popup = Popup::new("Help", help_text)
                .width_percent(60)
                .height_percent(70);

            popup.render(frame, area);
        }
    }
}
