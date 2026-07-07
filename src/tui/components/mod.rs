mod board_detail;
mod board_list;
mod main_page;
mod workspace_list;

#[cfg(all(debug_assertions, feature = "debug-tui"))]
mod logger;

pub use board_detail::BoardDetailComponent;
pub use board_list::BoardListComponent;
pub use main_page::MainPageComponent;
pub use workspace_list::WorkspaceListComponent;

#[cfg(all(debug_assertions, feature = "debug-tui"))]
pub use logger::LoggerComponent;
