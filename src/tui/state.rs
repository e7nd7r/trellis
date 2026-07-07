use crate::dto::{Card, List};

/// Application state for a board with its lists and cards
/// This composes the DTOs into a meaningful structure for the UI
#[derive(Debug, Clone)]
pub struct BoardState {
    #[allow(dead_code)]
    pub board_id: String,
    pub board_name: String,
    pub lists: Vec<ListState>,
}

/// State for a single list with its cards
#[derive(Debug, Clone)]
pub struct ListState {
    pub list: List,
    pub cards: Vec<Card>,
}

impl BoardState {
    pub fn new(board_id: String, board_name: String) -> Self {
        Self {
            board_id,
            board_name,
            lists: Vec::new(),
        }
    }

    pub fn set_lists(&mut self, lists: Vec<List>) {
        self.lists = lists
            .into_iter()
            .map(|list| ListState {
                list,
                cards: Vec::new(),
            })
            .collect();
    }

    pub fn set_cards_for_list(&mut self, list_id: &str, cards: Vec<Card>) {
        if let Some(list_state) = self.lists.iter_mut().find(|l| l.list.id == list_id) {
            list_state.cards = cards;
        }
    }
}
