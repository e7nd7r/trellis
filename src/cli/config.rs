use color_eyre::Result;

use crate::config::ConfigManager;

/// Handle the config command
pub async fn handle_config(consumer_key: &str, consumer_secret: &str) -> Result<()> {
    let config_manager = ConfigManager::new()?;

    println!("Setting Trello API credentials...");

    config_manager
        .set_consumer_credentials(consumer_key.to_string(), consumer_secret.to_string())?;

    println!(
        "✓ API credentials saved to: {}",
        config_manager.config_path().display()
    );
    println!("\nYou can now authenticate with: trello auth");

    Ok(())
}
