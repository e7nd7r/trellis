use color_eyre::Result;
use ratatui::{
    Frame,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph},
};
use throbber_widgets_tui::ThrobberState;

use crate::{
    trello::{self, TrelloClient},
    tui::{
        component::Component, event::Event, event_handler::EventSender, state::BoardState,
        widgets::CardWidget,
    },
};

/// Component for displaying board details with horizontal list panels
pub struct BoardDetailComponent {
    board_state: BoardState,
    client: TrelloClient,
    event_sender: EventSender,
    selected_list_index: usize,
    // Horizontal scroll offset (which list to start displaying from)
    scroll_offset: usize,
    // Last calculated visible count (updated during render)
    last_visible_count: usize,
    // Vertical scroll offset for cards in the selected list
    card_scroll_offset: usize,
    // Last calculated cards per list (updated during render)
    last_cards_per_list: usize,
    // Last calculated total cards in selected list (updated during render)
    last_total_cards: usize,
    // Loading state
    loading_lists: bool,
    loading_cards: Vec<String>, // List IDs that are currently loading cards
    throbber_state: ThrobberState,
}

impl BoardDetailComponent {
    pub fn new(
        board_name: String,
        board_id: String,
        client: TrelloClient,
        event_sender: EventSender,
    ) -> Self {
        let component = Self {
            board_state: BoardState::new(board_id.clone(), board_name),
            client,
            event_sender,
            selected_list_index: 0,
            scroll_offset: 0,
            last_visible_count: 4, // Default to max
            card_scroll_offset: 0,
            last_cards_per_list: 1,
            last_total_cards: 0,
            loading_lists: true,
            loading_cards: Vec::new(),
            throbber_state: ThrobberState::default(),
        };

        // Trigger loading lists
        component.load_lists(board_id);
        component
    }

    fn load_lists(&self, board_id: String) {
        let client = self.client.clone();
        let event_sender = self.event_sender.clone();

        tokio::spawn(async move {
            match trello::get_lists(&client, &board_id).await {
                Ok(lists) => {
                    log::info!("Loaded {} lists for board {}", lists.len(), board_id);
                    let _ = event_sender.send(Event::ListsLoaded(lists));
                }
                Err(e) => {
                    log::error!("Failed to load lists for board {}: {}", board_id, e);
                }
            }
        });
    }

    fn load_cards(&mut self, list_id: String) {
        // Mark this list as loading
        self.loading_cards.push(list_id.clone());

        let client = self.client.clone();
        let event_sender = self.event_sender.clone();

        tokio::spawn(async move {
            match trello::get_cards(&client, &list_id).await {
                Ok(cards) => {
                    log::info!("Loaded {} cards for list {}", cards.len(), list_id);
                    let _ = event_sender.send(Event::CardsLoaded {
                        list_id: list_id.clone(),
                        cards,
                    });
                }
                Err(e) => {
                    log::error!("Failed to load cards for list {}: {}", list_id, e);
                }
            }
        });
    }

    fn next_list(&mut self, visible_count: usize) {
        let list_count = self.board_state.lists.len();
        if list_count > 0 {
            self.selected_list_index = (self.selected_list_index + 1) % list_count;

            // Update scroll offset to keep selected list visible
            if self.selected_list_index >= self.scroll_offset + visible_count {
                self.scroll_offset = self.selected_list_index - visible_count + 1;
            } else if self.selected_list_index < self.scroll_offset {
                self.scroll_offset = self.selected_list_index;
            }

            // Reset card scroll when changing lists
            self.card_scroll_offset = 0;
        }
    }

    fn previous_list(&mut self, visible_count: usize) {
        let list_count = self.board_state.lists.len();
        if list_count > 0 {
            self.selected_list_index = if self.selected_list_index == 0 {
                list_count - 1
            } else {
                self.selected_list_index - 1
            };

            // Update scroll offset to keep selected list visible
            if self.selected_list_index < self.scroll_offset {
                self.scroll_offset = self.selected_list_index;
            } else if self.selected_list_index >= self.scroll_offset + visible_count {
                self.scroll_offset = self.selected_list_index - visible_count + 1;
            }

            // Reset card scroll when changing lists
            self.card_scroll_offset = 0;
        }
    }

    fn scroll_cards_down(&mut self, cards_per_list: usize, total_cards: usize) {
        log::debug!(
            "scroll_cards_down: cards_per_list={}, total_cards={}, current_offset={}",
            cards_per_list,
            total_cards,
            self.card_scroll_offset
        );
        if total_cards > cards_per_list {
            let max_offset = total_cards - cards_per_list;
            self.card_scroll_offset = (self.card_scroll_offset + 1).min(max_offset);
            log::debug!("New offset: {}", self.card_scroll_offset);
        } else {
            log::debug!(
                "Not scrolling: total_cards ({}) <= cards_per_list ({})",
                total_cards,
                cards_per_list
            );
        }
    }

    fn scroll_cards_up(&mut self) {
        log::debug!(
            "scroll_cards_up: current_offset={}",
            self.card_scroll_offset
        );
        if self.card_scroll_offset > 0 {
            self.card_scroll_offset -= 1;
            log::debug!("New offset: {}", self.card_scroll_offset);
        }
    }
}

impl Component for BoardDetailComponent {
    fn handle_event(&mut self, event: Event) -> Result<Option<Event>> {
        match event {
            Event::Next => {
                // j or Down arrow - scroll cards down
                let total_cards = self
                    .board_state
                    .lists
                    .get(self.selected_list_index)
                    .map(|ls| ls.cards.len())
                    .unwrap_or(0);

                log::info!(
                    "Event::Next: last_cards_per_list={}, total_cards={}",
                    self.last_cards_per_list,
                    total_cards
                );
                self.scroll_cards_down(self.last_cards_per_list, total_cards);
                Ok(None)
            }
            Event::Previous => {
                // k or Up arrow - scroll cards up
                self.scroll_cards_up();
                Ok(None)
            }
            Event::Key(key) => match key.code {
                crossterm::event::KeyCode::Char('h') | crossterm::event::KeyCode::Left => {
                    self.previous_list(self.last_visible_count);
                    Ok(None)
                }
                crossterm::event::KeyCode::Char('l') | crossterm::event::KeyCode::Right => {
                    self.next_list(self.last_visible_count);
                    Ok(None)
                }
                _ => Ok(Some(Event::Key(key))),
            },
            Event::ListsLoaded(lists) => {
                self.loading_lists = false;
                self.board_state.set_lists(lists);

                // Collect list IDs first to avoid borrow checker issues
                let list_ids: Vec<String> = self
                    .board_state
                    .lists
                    .iter()
                    .map(|ls| ls.list.id.clone())
                    .collect();

                // Load cards for all lists
                for list_id in list_ids {
                    self.load_cards(list_id);
                }

                // Select first list if available
                if !self.board_state.lists.is_empty() {
                    self.selected_list_index = 0;
                }

                Ok(None)
            }
            Event::CardsLoaded { list_id, cards } => {
                // Remove from loading list
                self.loading_cards.retain(|id| id != &list_id);

                // Update state with cards
                self.board_state.set_cards_for_list(&list_id, cards);

                Ok(None)
            }
            _ => Ok(Some(event)),
        }
    }

    fn update(&mut self) -> Result<()> {
        if self.loading_lists || !self.loading_cards.is_empty() {
            self.throbber_state.calc_next();
        }
        Ok(())
    }

    fn render(&mut self, frame: &mut Frame, area: Rect) {
        // Main layout: top bar + content + legend
        let main_chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3), // Top bar for board name
                Constraint::Min(0),    // Main content with list panels
                Constraint::Length(3), // Bottom legend
            ])
            .split(area);

        // Render top bar with board name
        let top_bar = Paragraph::new(Line::from(vec![
            Span::raw("Board: "),
            Span::styled(
                &self.board_state.board_name,
                Style::default().fg(Color::Cyan),
            ),
        ]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::White)),
        );

        frame.render_widget(top_bar, main_chunks[0]);

        // If still loading lists, show loading message
        if self.loading_lists {
            use throbber_widgets_tui::Throbber;
            let throbber = Throbber::default();
            let symbol = throbber.to_symbol_span(&self.throbber_state);

            let loading = Paragraph::new(Line::from(vec![
                "  ".into(),
                symbol,
                " Loading lists...".into(),
            ]))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(Color::White)),
            )
            .style(Style::default().fg(Color::DarkGray));

            frame.render_widget(loading, main_chunks[1]);
            frame.render_widget(
                Paragraph::new("").block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_style(Style::default().fg(Color::White)),
                ),
                main_chunks[2],
            );
            return;
        }

        // Calculate visible list count
        // Minimum width per list: 30 characters
        // Maximum visible lists: 4
        let min_list_width = 30u16;
        let available_width = main_chunks[1].width;
        let max_visible = 4usize;
        let list_count = self.board_state.lists.len();

        let calculated_visible = (available_width / min_list_width) as usize;
        let visible_count = calculated_visible.min(max_visible).min(list_count).max(1);

        // Store the visible count for event handling
        self.last_visible_count = visible_count;

        // Calculate the actual width for each list
        let list_width = available_width / visible_count as u16;

        // Determine which lists to display based on scroll offset
        let end_index = (self.scroll_offset + visible_count).min(list_count);
        let visible_lists = self.scroll_offset..end_index;

        // Create horizontal layout for visible list panels
        let mut constraints = vec![];
        for _ in 0..visible_count {
            constraints.push(Constraint::Length(list_width));
        }

        let list_chunks = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(constraints)
            .split(main_chunks[1]);

        // Render each visible list panel
        for (chunk_idx, list_idx) in visible_lists.enumerate() {
            if let Some(list_state) = self.board_state.lists.get(list_idx) {
                let is_selected = list_idx == self.selected_list_index;
                let border_color = if is_selected {
                    Color::Green
                } else {
                    Color::Cyan
                };

                let is_loading = self.loading_cards.contains(&list_state.list.id);

                let title = if is_selected {
                    if self.card_scroll_offset > 0 {
                        format!(
                            "{} (selected, scroll: {})",
                            list_state.list.name, self.card_scroll_offset
                        )
                    } else {
                        format!("{} (selected)", list_state.list.name)
                    }
                } else {
                    list_state.list.name.clone()
                };

                // Render list panel with title
                let list_block = Block::default()
                    .title(title)
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(border_color));

                let list_inner = list_block.inner(list_chunks[chunk_idx]);
                frame.render_widget(list_block, list_chunks[chunk_idx]);

                // Render content inside the list panel
                if is_loading {
                    use throbber_widgets_tui::Throbber;
                    let throbber = Throbber::default();
                    let symbol = throbber.to_symbol_span(&self.throbber_state);
                    let loading = Paragraph::new(Line::from(vec![
                        "  ".into(),
                        symbol,
                        " Loading cards...".into(),
                    ]));
                    frame.render_widget(loading, list_inner);
                } else if list_state.cards.is_empty() {
                    let empty = Paragraph::new(Line::from(Span::styled(
                        "No cards",
                        Style::default().fg(Color::DarkGray),
                    )));
                    frame.render_widget(empty, list_inner);
                } else {
                    // Calculate card heights - each card needs 5 lines (1 label + 2 title + 1 badges + 1 border)
                    let card_height = 5u16;
                    let spacing = 1u16; // Space between cards
                    let cards_per_list =
                        ((list_inner.height) / (card_height + spacing)).max(1) as usize;

                    let total_cards = list_state.cards.len();

                    // Store values for event handling if this is the selected list
                    if is_selected {
                        self.last_cards_per_list = cards_per_list;
                        self.last_total_cards = total_cards;
                        log::debug!(
                            "Render: list_idx={}, cards_per_list={}, total_cards={}, scroll_offset={}",
                            list_idx,
                            cards_per_list,
                            total_cards,
                            self.card_scroll_offset
                        );
                    }

                    // Calculate which cards to display based on scroll offset
                    let scroll_offset = if is_selected {
                        self.card_scroll_offset
                    } else {
                        0
                    };

                    let start_card = scroll_offset;
                    let end_card = (scroll_offset + cards_per_list).min(total_cards);
                    let visible_cards = end_card - start_card;

                    // Create layout for visible cards
                    let mut card_constraints = Vec::new();

                    for _ in 0..visible_cards {
                        card_constraints.push(Constraint::Length(card_height));
                        card_constraints.push(Constraint::Length(spacing));
                    }

                    // Add remainder space
                    card_constraints.push(Constraint::Min(0));

                    let card_chunks = Layout::default()
                        .direction(Direction::Vertical)
                        .constraints(card_constraints)
                        .split(list_inner);

                    // Render each card widget with scroll offset
                    for (i, card) in list_state
                        .cards
                        .iter()
                        .skip(start_card)
                        .take(visible_cards)
                        .enumerate()
                    {
                        let card_widget = CardWidget::new(card);
                        let chunk_idx = i * 2; // Account for spacing
                        card_widget.render(frame, card_chunks[chunk_idx]);
                    }
                }
            }
        }

        // Render bottom legend with scroll indicator
        let list_scroll_info = if list_count > visible_count {
            format!(
                " | Lists {}-{}/{} ",
                self.scroll_offset + 1,
                end_index,
                list_count
            )
        } else {
            String::new()
        };

        let card_scroll_info = if self.last_total_cards > self.last_cards_per_list {
            let start = self.card_scroll_offset + 1;
            let end =
                (self.card_scroll_offset + self.last_cards_per_list).min(self.last_total_cards);
            format!(" | Cards {}-{}/{} ", start, end, self.last_total_cards)
        } else {
            String::new()
        };

        let legend = Paragraph::new(Line::from(vec![
            Span::styled("h/l or ←/→", Style::default().fg(Color::Yellow)),
            Span::styled(" navigate lists", Style::default().fg(Color::DarkGray)),
            Span::styled(&list_scroll_info, Style::default().fg(Color::Cyan)),
            Span::styled(" | ", Style::default().fg(Color::DarkGray)),
            Span::styled("j/k or ↑/↓", Style::default().fg(Color::Yellow)),
            Span::styled(" scroll cards", Style::default().fg(Color::DarkGray)),
            Span::styled(&card_scroll_info, Style::default().fg(Color::Cyan)),
            Span::styled(" | ", Style::default().fg(Color::DarkGray)),
            Span::styled("Esc", Style::default().fg(Color::Yellow)),
            Span::styled(" back | ", Style::default().fg(Color::DarkGray)),
            Span::styled("q", Style::default().fg(Color::Yellow)),
            Span::styled(" quit", Style::default().fg(Color::DarkGray)),
        ]))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::White)),
        );

        frame.render_widget(legend, main_chunks[2]);
    }
}
