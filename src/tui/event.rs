use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use crate::dto::{Board, Card, List, Workspace};

use super::page::Page;

/// Events that can occur in the TUI
#[derive(Debug, Clone)]
pub enum Event {
    /// Key press event
    Key(KeyEvent),
    /// Request to quit the application
    Quit,
    /// Navigate to the next item
    Next,
    /// Navigate to the previous item
    Previous,
    /// Select/activate current item
    Select,
    /// Go back/cancel
    Back,
    /// Refresh data
    Refresh,
    /// Navigate to a specific page
    NavigateToPage(Page),
    /// Workspaces loaded from API
    WorkspacesLoaded(Vec<Workspace>),
    /// Boards loaded from API
    BoardsLoaded(Vec<Board>),
    /// Open a board detail page
    OpenBoard(Board),
    /// Lists loaded from API for a board
    ListsLoaded(Vec<List>),
    /// Cards loaded from API for a list
    CardsLoaded { list_id: String, cards: Vec<Card> },
}

impl PartialEq for Event {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Event::Key(a), Event::Key(b)) => a == b,
            (Event::Quit, Event::Quit) => true,
            (Event::Next, Event::Next) => true,
            (Event::Previous, Event::Previous) => true,
            (Event::Select, Event::Select) => true,
            (Event::Back, Event::Back) => true,
            (Event::Refresh, Event::Refresh) => true,
            (Event::NavigateToPage(a), Event::NavigateToPage(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Event {}

impl Event {
    /// Convert a KeyEvent into an application Event
    pub fn from_key_event(key: KeyEvent) -> Self {
        match key.code {
            KeyCode::Char('q') => Event::Quit,
            KeyCode::Esc => Event::Back,
            KeyCode::Char('j') | KeyCode::Down => Event::Next,
            KeyCode::Char('k') | KeyCode::Up => Event::Previous,
            KeyCode::Enter => Event::Select,
            KeyCode::Backspace => Event::Back,
            KeyCode::Char('r') if key.modifiers.contains(KeyModifiers::CONTROL) => Event::Refresh,
            #[cfg(all(debug_assertions, feature = "debug-tui"))]
            KeyCode::Char('D') => Event::NavigateToPage(Page::Logger),
            #[cfg(all(debug_assertions, feature = "debug-tui"))]
            KeyCode::Char('d') => Event::NavigateToPage(Page::Logger),
            _ => Event::Key(key),
        }
    }
}
