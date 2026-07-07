//! Date/time utilities for Trello API
//!
//! Handles timezone resolution, UTC conversion, and date formatting.
//! Resolves timezone with precedence: project config > user config > system timezone.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;
use color_eyre::Result;

use crate::config::ConfigManager;
use crate::project_config::ProjectConfigManager;

/// Get the effective timezone string with precedence:
/// 1. Project config (trello-project.toml)
/// 2. User config (~/.config/trellocli/config.toml)
/// 3. System timezone
pub fn get_effective_timezone() -> Result<String> {
    // Try project config first
    if let Ok(project_manager) = ProjectConfigManager::new()
        && let Ok(project_config) = project_manager.load()
        && let Some(tz) = project_config.timezone
    {
        return Ok(tz);
    }

    // Try user config
    if let Ok(config_manager) = ConfigManager::new()
        && let Ok(config) = config_manager.load()
        && let Some(tz) = config.timezone
    {
        return Ok(tz);
    }

    // Fall back to system timezone
    iana_time_zone::get_timezone()
        .map_err(|e| color_eyre::eyre::eyre!("Failed to get system timezone: {}", e))
}

/// Get the effective timezone as a parsed Tz, falling back to UTC on error
pub fn get_effective_tz() -> Tz {
    get_effective_timezone()
        .ok()
        .and_then(|s| s.parse::<Tz>().ok())
        .unwrap_or(chrono_tz::UTC)
}

/// Parse a timezone string into a chrono_tz::Tz
pub fn parse_timezone(tz_str: &str) -> Result<Tz> {
    tz_str.parse::<Tz>().map_err(|_| {
        color_eyre::eyre::eyre!(
            "Invalid timezone: '{}'. Use IANA format like 'America/New_York' or 'Europe/London'",
            tz_str
        )
    })
}

/// Convert a local date and time to UTC ISO 8601 string for Trello API
///
/// # Arguments
/// * `date` - Date in YYYY-MM-DD format
/// * `time` - Time in HH:MM format (24-hour)
/// * `tz_str` - Timezone string (e.g., "America/New_York")
///
/// # Returns
/// UTC datetime in ISO 8601 format (e.g., "2025-01-20T22:00:00Z")
pub fn local_to_utc(date: &str, time: &str, tz_str: &str) -> Result<String> {
    let naive_date = NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|e| {
        color_eyre::eyre::eyre!("Invalid date format '{}': {}. Use YYYY-MM-DD", date, e)
    })?;

    let naive_time = NaiveTime::parse_from_str(time, "%H:%M").map_err(|e| {
        color_eyre::eyre::eyre!("Invalid time format '{}': {}. Use HH:MM (24-hour)", time, e)
    })?;

    let naive_datetime = NaiveDateTime::new(naive_date, naive_time);
    let tz = parse_timezone(tz_str)?;

    let local_datetime = tz
        .from_local_datetime(&naive_datetime)
        .single()
        .ok_or_else(|| {
            color_eyre::eyre::eyre!(
                "Ambiguous or invalid local time '{}T{}' in timezone '{}'",
                date,
                time,
                tz_str
            )
        })?;

    let utc_datetime: DateTime<Utc> = local_datetime.with_timezone(&Utc);
    Ok(utc_datetime.format("%Y-%m-%dT%H:%M:%SZ").to_string())
}

/// Convert a date and optional time to UTC ISO 8601 string
///
/// If time is not provided, defaults to 17:00 (5 PM) local time for due dates.
pub fn date_to_utc(date: &str, time: Option<&str>, tz_str: &str) -> Result<String> {
    let time = time.unwrap_or("17:00");
    local_to_utc(date, time, tz_str)
}

/// Format a UTC datetime string to "YYYY-MM-DD HH:MM TZ (HH:MM UTC)" format
pub fn format_datetime_local(utc_str: &str, tz: &Tz) -> String {
    if let Ok(utc_dt) = utc_str.parse::<DateTime<Utc>>() {
        let local_dt = utc_dt.with_timezone(tz);
        let utc_time = utc_dt.format("%H:%M").to_string();
        format!(
            "{} ({} UTC)",
            local_dt.format("%Y-%m-%d %H:%M %Z"),
            utc_time
        )
    } else {
        utc_str.to_string()
    }
}

/// Extract the local date from a UTC datetime string
///
/// Converts the UTC datetime to the effective timezone and returns just the date.
/// This ensures dates don't shift due to timezone differences.
pub fn extract_date_local(utc_datetime: Option<&String>) -> Option<String> {
    utc_datetime.map(|dt| {
        if let Ok(utc_dt) = dt.parse::<DateTime<Utc>>() {
            let tz = get_effective_tz();
            let local_dt = utc_dt.with_timezone(&tz);
            local_dt.format("%Y-%m-%d").to_string()
        } else if let Some(t_idx) = dt.find('T') {
            dt[..t_idx].to_string()
        } else {
            dt.clone()
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_local_to_utc_new_york() {
        let result = local_to_utc("2025-01-15", "17:00", "America/New_York").unwrap();
        assert_eq!(result, "2025-01-15T22:00:00Z");
    }

    #[test]
    fn test_local_to_utc_los_angeles() {
        let result = local_to_utc("2025-01-15", "17:00", "America/Los_Angeles").unwrap();
        assert_eq!(result, "2025-01-16T01:00:00Z");
    }

    #[test]
    fn test_local_to_utc_utc() {
        let result = local_to_utc("2025-01-15", "17:00", "UTC").unwrap();
        assert_eq!(result, "2025-01-15T17:00:00Z");
    }

    #[test]
    fn test_invalid_timezone() {
        assert!(local_to_utc("2025-01-15", "17:00", "Invalid/Timezone").is_err());
    }

    #[test]
    fn test_date_to_utc_with_default_time() {
        let result = date_to_utc("2025-01-15", None, "UTC").unwrap();
        assert_eq!(result, "2025-01-15T17:00:00Z");
    }

    #[test]
    fn test_format_datetime_local() {
        let tz: Tz = "America/New_York".parse().unwrap();
        let result = format_datetime_local("2025-01-15T22:00:00Z", &tz);
        assert_eq!(result, "2025-01-15 17:00 EST (22:00 UTC)");
    }

    #[test]
    fn test_format_datetime_local_date_shift() {
        let tz: Tz = "America/Los_Angeles".parse().unwrap();
        let result = format_datetime_local("2025-01-16T01:00:00Z", &tz);
        assert_eq!(result, "2025-01-15 17:00 PST (01:00 UTC)");
    }

    #[test]
    fn test_extract_date_local_fallback() {
        let dt = "2025-01-15T17:00:00".to_string();
        let result = extract_date_local(Some(&dt));
        assert_eq!(result, Some("2025-01-15".to_string()));
    }

    #[test]
    fn test_extract_date_local_none() {
        assert!(extract_date_local(None).is_none());
    }

    #[test]
    fn test_system_timezone_is_valid() {
        let tz_str = iana_time_zone::get_timezone().unwrap();
        assert!(!tz_str.is_empty());
        assert!(parse_timezone(&tz_str).is_ok());
    }

    #[test]
    fn test_parse_timezone_valid() {
        assert!(parse_timezone("America/New_York").is_ok());
        assert!(parse_timezone("UTC").is_ok());
    }

    #[test]
    fn test_parse_timezone_invalid() {
        assert!(parse_timezone("Invalid/Zone").is_err());
    }
}
