use color_eyre::Result;

use trellis::auth::{App, OauthEndpoints};
use trellis::cli::Cli;
use trellis::config::{AppConfig, ConfigManager};

#[tokio::main]
async fn main() -> Result<()> {
    color_eyre::install()?;

    let cli = Cli::new();

    // Load consumer credentials from config (if available)
    let config_manager = ConfigManager::new()?;
    let config = match (
        config_manager.get_consumer_key()?,
        config_manager.get_consumer_secret()?,
    ) {
        (Some(consumer_key), Some(consumer_secret)) => Some(AppConfig {
            consumer_key: consumer_key.clone(),
            consumer_secret: consumer_secret.clone(),
            endpoints: OauthEndpoints {
                req_token: "https://trello.com/1/OAuthGetRequestToken".to_string(),
                access_token: "https://trello.com/1/OAuthGetAccessToken".to_string(),
                authorize: "https://trello.com/1/OAuthAuthorizeToken".to_string(),
            },
            app: App {
                name: "trellorust".to_string(),
                consumer_key,
                consumer_secret,
            },
        }),
        _ => None,
    };

    cli.run(config.as_ref()).await?;

    Ok(())
}
