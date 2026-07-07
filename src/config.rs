use std::fs;
use std::path::PathBuf;

use color_eyre::Result;
use serde::{Deserialize, Serialize};

use crate::auth::{App, Authorization, OauthEndpoints};

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct Configuration {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub credentials: Option<Credentials>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumer_key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumer_secret: Option<String>,
    /// Default timezone for date/time handling (e.g., "America/New_York", "Europe/London")
    /// Can be overridden at project level in trello-project.toml
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Credentials {
    pub token: String,
    pub token_secret: String,
}

impl From<Authorization> for Credentials {
    fn from(auth: Authorization) -> Self {
        Self {
            token: auth.token,
            token_secret: auth.token_secret,
        }
    }
}

impl From<Credentials> for Authorization {
    fn from(creds: Credentials) -> Self {
        Self {
            token: creds.token,
            token_secret: creds.token_secret,
        }
    }
}

/// Application configuration with credentials and OAuth settings
pub struct AppConfig {
    pub consumer_key: String,
    pub consumer_secret: String,
    pub endpoints: OauthEndpoints,
    pub app: App,
}

pub struct ConfigManager {
    config_file: PathBuf,
}

impl ConfigManager {
    pub fn new() -> Result<Self> {
        let home_dir = dirs::home_dir()
            .ok_or_else(|| color_eyre::eyre::eyre!("Could not find home directory"))?;

        let config_dir = home_dir.join(".config").join("trellocli");
        let config_file = config_dir.join("config.toml");

        fs::create_dir_all(&config_dir)?;

        Ok(Self { config_file })
    }

    pub fn load(&self) -> Result<Configuration> {
        if !self.config_file.exists() {
            return Ok(Configuration::default());
        }

        let toml_str = fs::read_to_string(&self.config_file)?;
        let config: Configuration = toml::from_str(&toml_str)?;

        Ok(config)
    }

    pub fn save(&self, config: &Configuration) -> Result<()> {
        let toml_str = toml::to_string_pretty(&config)?;
        fs::write(&self.config_file, toml_str)?;

        Ok(())
    }

    pub fn get_credentials(&self) -> Result<Option<Authorization>> {
        let config = self.load()?;
        Ok(config.credentials.map(|c| c.into()))
    }

    pub fn set_credentials(&self, auth: &Authorization) -> Result<()> {
        let mut config = self.load()?;
        config.credentials = Some(auth.clone().into());
        self.save(&config)?;

        Ok(())
    }

    pub fn config_path(&self) -> &PathBuf {
        &self.config_file
    }

    pub fn config_dir(&self) -> PathBuf {
        self.config_file
            .parent()
            .expect("Config file should have a parent directory")
            .to_path_buf()
    }

    pub fn get_consumer_key(&self) -> Result<Option<String>> {
        let config = self.load()?;
        Ok(config.consumer_key)
    }

    pub fn get_consumer_secret(&self) -> Result<Option<String>> {
        let config = self.load()?;
        Ok(config.consumer_secret)
    }

    pub fn set_consumer_credentials(&self, key: String, secret: String) -> Result<()> {
        let mut config = self.load()?;
        config.consumer_key = Some(key);
        config.consumer_secret = Some(secret);
        self.save(&config)?;
        Ok(())
    }
}
