/// Represents different pages/screens in the TUI
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    /// Main page with welcome and navigation
    #[default]
    Main,
    /// Board detail page showing lists
    BoardDetail,
    /// Debug logger page (only available in debug builds)
    #[cfg(all(debug_assertions, feature = "debug-tui"))]
    Logger,
}

impl Page {
    /// Get the title for this page
    #[allow(dead_code)]
    pub fn title(&self) -> &'static str {
        match self {
            Page::Main => "Trello TUI",
            Page::BoardDetail => "Board Detail",
            #[cfg(all(debug_assertions, feature = "debug-tui"))]
            Page::Logger => "Debug Logger",
        }
    }

    /// Get help text for keyboard shortcuts specific to this page
    #[allow(dead_code)]
    pub fn help_text(&self) -> &'static str {
        match self {
            Page::Main => "Press 'D' for debug logs | 'q' to quit",
            Page::BoardDetail => {
                "Press 'Esc' to go back | 'h/l or ←/→' to navigate lists | 'q' to quit"
            }
            #[cfg(all(debug_assertions, feature = "debug-tui"))]
            Page::Logger => "Press 'Esc' to go back | 'q' to quit",
        }
    }
}
