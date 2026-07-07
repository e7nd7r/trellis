use color_eyre::Result;

use crate::auth::{App, Authenticator, OauthEndpoints};
use crate::config::ConfigManager;

use super::AppConfig;
use super::widgets::Spinner;

pub async fn handle_auth(config: &AppConfig) -> Result<()> {
    let config_manager = ConfigManager::new()?;

    println!("Starting Trello authentication...");

    let authenticator = Authenticator::new(
        App {
            name: config.app.name.clone(),
            consumer_key: config.app.consumer_key.clone(),
            consumer_secret: config.app.consumer_secret.clone(),
        },
        OauthEndpoints {
            req_token: config.endpoints.req_token.clone(),
            access_token: config.endpoints.access_token.clone(),
            authorize: config.endpoints.authorize.clone(),
        },
        "never".to_string(),
        "read,write".to_string(),
    );

    let spinner = Spinner::new("Waiting for authorization...");

    let auth = authenticator.get_authorization().await?;

    spinner.finish();

    config_manager.set_credentials(&auth)?;

    println!("Authentication successful!");
    println!("Configuration saved to: {:?}", config_manager.config_path());

    Ok(())
}
