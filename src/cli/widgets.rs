use indicatif::{ProgressBar, ProgressStyle};

pub struct Spinner {
    progress_bar: ProgressBar,
}

impl Spinner {
    pub fn new(message: &str) -> Self {
        let progress_bar = ProgressBar::new_spinner();
        progress_bar.set_style(
            ProgressStyle::default_spinner()
                .template("{spinner:.green} {msg}")
                .unwrap()
                .tick_strings(&["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"]),
        );
        progress_bar.set_message(message.to_string());
        progress_bar.enable_steady_tick(std::time::Duration::from_millis(100));

        Self { progress_bar }
    }

    pub fn finish(self) {
        self.progress_bar.finish_and_clear();
    }
}
