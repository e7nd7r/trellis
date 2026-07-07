use std::time::Duration;

use color_eyre::Result;
use crossterm::event::{Event as CrosstermEvent, KeyEventKind, poll, read};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

use super::event::Event;

/// Commands that can be sent to the event handler
#[derive(Debug)]
pub enum EventCommand {
    /// Stop the event handler
    Stop,
}

/// Event handler that runs in the background
pub struct EventHandler {
    /// Channel to send events to the application
    event_tx: UnboundedSender<Event>,
    /// Channel to receive commands
    command_rx: UnboundedReceiver<EventCommand>,
}

impl EventHandler {
    /// Create a new event handler with channels
    pub fn new() -> (Self, EventReceiver, EventSender) {
        let (event_tx, event_rx) = mpsc::unbounded_channel();
        let (command_tx, command_rx) = mpsc::unbounded_channel();

        let handler = Self {
            event_tx: event_tx.clone(),
            command_rx,
        };

        let receiver = EventReceiver { event_rx };
        let sender = EventSender {
            event_tx,
            command_tx,
        };

        (handler, receiver, sender)
    }

    /// Run the event handler (blocking)
    /// This should be run in a separate thread since it uses blocking I/O
    pub fn run(mut self) -> Result<()> {
        loop {
            // Check for commands (non-blocking)
            if let Ok(command) = self.command_rx.try_recv() {
                match command {
                    EventCommand::Stop => break,
                }
            }

            // Poll for keyboard events (with timeout to check commands periodically)
            if poll(Duration::from_millis(100))?
                && let CrosstermEvent::Key(key) = read()?
                && key.kind == KeyEventKind::Press
            {
                let app_event = Event::from_key_event(key);
                // Send event to application
                // If send fails, channel is closed, so we should stop
                if self.event_tx.send(app_event).is_err() {
                    break;
                }
            }
        }

        Ok(())
    }
}

/// Receiver side of the event channel
pub struct EventReceiver {
    event_rx: UnboundedReceiver<Event>,
}

impl EventReceiver {
    /// Try to receive an event (non-blocking)
    pub fn try_recv(&mut self) -> Option<Event> {
        self.event_rx.try_recv().ok()
    }

    /// Receive an event (async, blocking)
    #[allow(dead_code)]
    pub async fn recv(&mut self) -> Option<Event> {
        self.event_rx.recv().await
    }
}

/// Sender side of the event channel (for async operations to send events)
#[derive(Clone)]
pub struct EventSender {
    event_tx: UnboundedSender<Event>,
    command_tx: UnboundedSender<EventCommand>,
}

impl EventSender {
    /// Send an event to the application
    #[allow(dead_code)]
    pub fn send(&self, event: Event) -> Result<()> {
        self.event_tx
            .send(event)
            .map_err(|e| color_eyre::eyre::eyre!("Failed to send event: {}", e))
    }

    /// Stop the event handler
    pub fn stop(&self) -> Result<()> {
        self.command_tx
            .send(EventCommand::Stop)
            .map_err(|e| color_eyre::eyre::eyre!("Failed to send stop command: {}", e))
    }
}
