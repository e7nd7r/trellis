//! Version tracking for database schema compatibility
//!
//! This module manages version tracking to ensure database schema compatibility.
//! When the major version changes, the vector database should be deleted and re-indexed.
//!
//! ## Version File Location
//!
//! The version is stored in `~/.trellis/version`
//!
//! ## Version Check Logic
//!
//! On startup:
//! 1. Read stored major version from `~/.trellis/version`
//! 2. Compare with app's current major version
//! 3. If mismatch OR version file missing: database recreation is needed
//! 4. Minor/patch version changes don't trigger recreation

use std::fs;
use std::path::PathBuf;

use color_eyre::Result;

/// Current application version from Cargo.toml
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Extract major version number from semantic version string
fn get_major_version(version: &str) -> Option<u32> {
    version.split('.').next()?.parse().ok()
}

/// Get the path to the version file
fn get_version_file_path() -> Result<PathBuf> {
    let home = dirs::home_dir()
        .ok_or_else(|| color_eyre::eyre::eyre!("Could not determine home directory"))?;
    Ok(home.join(".trellis").join("version"))
}

/// Read the stored major version from the version file
fn read_stored_version() -> Result<Option<u32>> {
    let version_path = get_version_file_path()?;

    if !version_path.exists() {
        return Ok(None);
    }

    let content = fs::read_to_string(&version_path)?;
    let major = content.trim().parse::<u32>().ok();
    Ok(major)
}

/// Write the current major version to the version file
pub fn write_current_version() -> Result<()> {
    let version_path = get_version_file_path()?;

    // Ensure directory exists
    if let Some(parent) = version_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let major = get_major_version(APP_VERSION)
        .ok_or_else(|| color_eyre::eyre::eyre!("Invalid app version format"))?;

    fs::write(&version_path, major.to_string())?;

    tracing::debug!(
        version_file = %version_path.display(),
        major_version = major,
        "Version file updated"
    );

    Ok(())
}

/// Check if the database needs to be recreated due to version changes
///
/// Returns `true` if:
/// - Version file is missing (first run after this feature was added)
/// - Major version has changed
///
/// Returns `false` if major version matches (minor/patch changes are OK)
pub fn needs_database_recreation() -> Result<bool> {
    let current_major = get_major_version(APP_VERSION)
        .ok_or_else(|| color_eyre::eyre::eyre!("Invalid app version format: {}", APP_VERSION))?;

    let stored_major = read_stored_version()?;

    tracing::debug!(
        current_major = current_major,
        stored_major = ?stored_major,
        "Checking version compatibility"
    );

    match stored_major {
        Some(stored) if stored == current_major => {
            tracing::debug!("Version compatible");
            Ok(false)
        }
        Some(stored) => {
            tracing::info!(
                stored_version = stored,
                current_version = current_major,
                "Major version changed, database recreation needed"
            );
            Ok(true)
        }
        None => {
            tracing::info!(
                current_version = current_major,
                "Version file missing, database recreation needed"
            );
            Ok(true)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_get_major_version() {
        assert_eq!(get_major_version("0.1.0"), Some(0));
        assert_eq!(get_major_version("1.0.0"), Some(1));
        assert_eq!(get_major_version("2.5.10"), Some(2));
        assert_eq!(get_major_version("10.0.0-beta"), Some(10));
        assert_eq!(get_major_version("invalid"), None);
        assert_eq!(get_major_version(""), None);
    }

    #[test]
    fn test_app_version_is_valid() {
        assert!(get_major_version(APP_VERSION).is_some());
    }
}
