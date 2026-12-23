//! Timestamps and positions: how the CLI writes and reads them.

use chrono::{DateTime, Local, SecondsFormat, Utc};
use serde_json::Number;

/// The current time as the RFC 3339 UTC string the CLI writes into timestamps.
pub fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Short form of a stored timestamp for tables (`2026-01-02 03:04`, UTC), or
/// the stored text unchanged if it is not valid RFC 3339.
pub fn short_time(stored: &str) -> String {
    DateTime::parse_from_rfc3339(stored)
        .map(|t| t.with_timezone(&Utc).format("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_else(|_| stored.to_string())
}

/// The beginning of an id, as shown in tables. Usually enough to name the item.
pub fn short_id(id: &str) -> String {
    id.chars().take(8).collect()
}

/// Today's date where the user is.
pub fn today() -> String {
    Local::now().date_naive().to_string()
}

/// Numeric value of an optional `position`; a missing one counts as 0.
pub fn position_of(position: &Option<Number>) -> f64 {
    position.as_ref().and_then(Number::as_f64).unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_defaults_to_zero() {
        assert_eq!(position_of(&Number::from_f64(1.5)), 1.5);
        assert_eq!(position_of(&None), 0.0);
    }

    #[test]
    fn short_time_formats_or_falls_back() {
        assert_eq!(short_time("2026-01-02T03:04:05+02:00"), "2026-01-02 01:04");
        assert_eq!(short_time("yesterday"), "yesterday");
        assert!(DateTime::parse_from_rfc3339(&now()).is_ok());
    }
}
