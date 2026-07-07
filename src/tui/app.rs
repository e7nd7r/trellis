use color_eyre::Result;
use ratatui::Frame;

use crate::{
    config::{AppConfig, ConfigManager},
    trello::TrelloClient,
};

use super::{
    component::Component,
    components::{BoardDetailComponent, MainPageComponent},
    event::Event,
    event_handler::EventSender,
    page::Page,
};

#[cfg(all(debug_assertions, feature = "debug-tui"))]
use super::components::LoggerComponent;

/// Application state
pub struct App {
    /// Whether the app should quit
    should_quit: bool,
    /// Current active page
    current_page: Page,
    /// Current active component
    current_component: Box<dyn Component>,
    /// Board detail component
    board_detail_component: Option<BoardDetailComponent>,
    /// Event sender for async operations
    event_sender: EventSender,
    /// Trello client for API calls
    client: TrelloClient,
    /// Logger component (only available in debug builds)
    #[cfg(all(debug_assertions, feature = "debug-tui"))]
    logger_component: LoggerComponent,
}

impl App {
    pub fn new(event_sender: EventSender, config: &AppConfig) -> Result<Self> {
        // Load auth credentials
        let config_manager = ConfigManager::new()?;
        let auth = config_manager.get_credentials()?.ok_or_else(|| {
            color_eyre::eyre::eyre!("Not authenticated. Please run 'auth' command first.")
        })?;

        // Create Trello client
        let client = TrelloClient::new(
            config.consumer_key.clone(),
            config.consumer_secret.clone(),
            auth,
        );

        Ok(Self {
            should_quit: false,
            current_page: Page::default(),
            current_component: Box::new(MainPageComponent::new(
                client.clone(),
                event_sender.clone(),
            )),
            board_detail_component: None,
            event_sender,
            client,
            #[cfg(all(debug_assertions, feature = "debug-tui"))]
            logger_component: LoggerComponent::new(),
        })
    }

    /// Get a reference to the event sender
    #[allow(dead_code)]
    pub fn event_sender(&self) -> &EventSender {
        &self.event_sender
    }

    /// Check if the app should quit
    pub fn should_quit(&self) -> bool {
        self.should_quit
    }

    /// Handle an event
    pub fn handle_event(&mut self, event: Event) -> Result<()> {
        // Check for quit event
        if event == Event::Quit {
            self.should_quit = true;
            return Ok(());
        }

        // Handle page navigation
        if let Event::NavigateToPage(page) = event {
            self.current_page = page;
            log::info!("Navigated to page: {:?}", page);
            return Ok(());
        }

        // Handle back navigation - return to main page
        if event == Event::Back && self.current_page != Page::Main {
            self.current_page = Page::Main;
            self.board_detail_component = None;
            log::info!("Navigated back to main page");
            return Ok(());
        }

        // Handle board opening
        if let Event::OpenBoard(board) = event {
            self.board_detail_component = Some(BoardDetailComponent::new(
                board.name.clone(),
                board.id.clone(),
                self.client.clone(),
                self.event_sender.clone(),
            ));
            self.current_page = Page::BoardDetail;
            log::info!("Opened board: {}", board.name);
            return Ok(());
        }

        // Route events to the appropriate component based on current page
        match self.current_page {
            Page::Main => {
                // Pass event to current component
                if let Some(returned_event) = self.current_component.handle_event(event)? {
                    match returned_event {
                        Event::Quit => self.should_quit = true,
                        Event::NavigateToPage(page) => {
                            self.current_page = page;
                            log::info!("Navigated to page: {:?}", page);
                        }
                        Event::OpenBoard(board) => {
                            self.board_detail_component = Some(BoardDetailComponent::new(
                                board.name.clone(),
                                board.id.clone(),
                                self.client.clone(),
                                self.event_sender.clone(),
                            ));
                            self.current_page = Page::BoardDetail;
                            log::info!("Opened board: {}", board.name);
                        }
                        _ => {}
                    }
                }
            }
            Page::BoardDetail => {
                if let Some(board_detail) = &mut self.board_detail_component
                    && let Some(returned_event) = board_detail.handle_event(event)?
                {
                    match returned_event {
                        Event::Quit => self.should_quit = true,
                        Event::Back => {
                            self.current_page = Page::Main;
                            self.board_detail_component = None;
                            log::info!("Navigated back to main page");
                        }
                        _ => {}
                    }
                }
            }
            #[cfg(all(debug_assertions, feature = "debug-tui"))]
            Page::Logger => {
                // Pass event to logger component
                if let Some(returned_event) = self.logger_component.handle_event(event)? {
                    match returned_event {
                        Event::Quit => self.should_quit = true,
                        Event::Back => {
                            self.current_page = Page::Main;
                            log::info!("Navigated back to main page");
                        }
                        _ => {}
                    }
                }
            }
        }

        Ok(())
    }

    /// Update application state
    pub fn update(&mut self) -> Result<()> {
        match self.current_page {
            Page::Main => {
                self.current_component.update()?;
            }
            Page::BoardDetail => {
                if let Some(board_detail) = &mut self.board_detail_component {
                    board_detail.update()?;
                }
            }
            #[cfg(all(debug_assertions, feature = "debug-tui"))]
            Page::Logger => {}
        }
        Ok(())
    }

    /// Render the application
    pub fn render(&mut self, frame: &mut Frame) {
        let area = frame.area();

        // Render the appropriate component based on current page
        match self.current_page {
            Page::Main => {
                self.current_component.render(frame, area);
            }
            Page::BoardDetail => {
                if let Some(board_detail) = &mut self.board_detail_component {
                    board_detail.render(frame, area);
                }
            }
            #[cfg(all(debug_assertions, feature = "debug-tui"))]
            Page::Logger => {
                self.logger_component.render(frame, area);
            }
        }
    }
}
