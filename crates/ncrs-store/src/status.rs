//! What the bridge reports, validated once at the border.

use jsonc_parser::{parse_to_value, JsonValue, ParseOptions};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Environment {
    Production,
    Sandbox,
    Xcode,
}

impl Environment {
    fn name(self) -> &'static str {
        match self {
            Self::Production => "production",
            Self::Sandbox => "sandbox",
            Self::Xcode => "xcode",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        match name {
            "production" => Some(Self::Production),
            "sandbox" => Some(Self::Sandbox),
            "xcode" => Some(Self::Xcode),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoreStatus {
    pub environment: Option<Environment>,
    pub original_app_version: Option<String>,
    /// Unix seconds of the purchase of the trial product.
    pub trial_started_at: Option<i64>,
    pub full_purchased: bool,
    /// Unix seconds of the newest date Apple signed in a verified answer. A
    /// floor for the clock, so a clock set back cannot stretch the trial.
    pub signed_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// The store or the bridge reported a problem.
    Store(String),
    /// The answer was not the JSON the bridge promises.
    Malformed(String),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Store(message) => write!(f, "store: {message}"),
            Self::Malformed(message) => write!(f, "malformed store answer: {message}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl StoreStatus {
    /// Reads the status JSON. An `error` field becomes `Err`: a status without
    /// the app transaction says nothing about the purchase.
    pub fn from_json(text: &str) -> Result<Self, StoreError> {
        let Ok(Some(JsonValue::Object(object))) = parse_to_value(text, &ParseOptions::default())
        else {
            return Err(StoreError::Malformed(text.chars().take(120).collect()));
        };
        if let Some(message) = object.get_string("error") {
            return Err(StoreError::Store(message.to_string()));
        }
        Ok(Self {
            environment: object
                .get_string("environment")
                .and_then(|name| Environment::from_name(name)),
            original_app_version: object
                .get_string("original_app_version")
                .map(ToString::to_string),
            trial_started_at: object
                .get_number("trial_started_at")
                .and_then(|number| number.parse().ok()),
            full_purchased: object.get_boolean("full_purchased").unwrap_or(false),
            signed_at: object
                .get_number("signed_at")
                .and_then(|number| number.parse().ok()),
        })
    }

    pub fn to_json(&self) -> String {
        let environment = self.environment.map_or_else(
            || "null".to_owned(),
            |value| format!("\"{}\"", value.name()),
        );
        let version = self
            .original_app_version
            .as_deref()
            .map_or_else(|| "null".to_owned(), json_string);
        let started = self
            .trial_started_at
            .map_or_else(|| "null".to_owned(), |value| value.to_string());
        let signed = self
            .signed_at
            .map_or_else(|| "null".to_owned(), |value| value.to_string());
        format!(
            "{{\"environment\":{environment},\"original_app_version\":{version},\"trial_started_at\":{started},\"full_purchased\":{},\"signed_at\":{signed}}}",
            self.full_purchased
        )
    }
}

fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            control if control.is_control() => {
                out.push_str(&format!("\\u{:04x}", u32::from(control)))
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entitlement::{entitlement, Entitlement};

    #[test]
    fn reads_the_bridge_answer() {
        let status = StoreStatus::from_json(
            r#"{"environment":"production","original_app_version":"1.6.0","trial_started_at":1700000000,"full_purchased":false,"error":null}"#,
        )
        .unwrap_or_default();
        assert_eq!(status.environment, Some(Environment::Production));
        assert_eq!(status.original_app_version.as_deref(), Some("1.6.0"));
        assert_eq!(status.trial_started_at, Some(1_700_000_000));
    }

    #[test]
    fn an_error_field_is_an_error() {
        let result = StoreStatus::from_json(r#"{"error":"app transaction: nope"}"#);
        assert_eq!(
            result,
            Err(StoreError::Store("app transaction: nope".to_owned()))
        );
    }

    #[test]
    fn garbage_is_malformed() {
        assert!(matches!(
            StoreStatus::from_json("not json"),
            Err(StoreError::Malformed(_))
        ));
    }

    #[test]
    fn a_cache_that_claims_the_system_is_unsupported_locks_nothing_open() {
        let status = StoreStatus::from_json(
            r#"{"environment":"production","original_app_version":"1.7.0","trial_started_at":null,"full_purchased":false,"unsupported":true}"#,
        )
        .unwrap_or_default();
        assert_eq!(
            entitlement(Ok(status), None, 0, None),
            Entitlement::TrialNotStarted
        );
    }

    #[test]
    fn json_round_trips() {
        let status = StoreStatus {
            environment: Some(Environment::Sandbox),
            original_app_version: Some("1.\"0".to_owned()),
            trial_started_at: Some(-5),
            full_purchased: true,
            signed_at: Some(1_700_000_000),
        };
        assert_eq!(StoreStatus::from_json(&status.to_json()), Ok(status));
    }

    #[test]
    fn reads_the_signed_date_of_the_bridge() {
        let with = StoreStatus::from_json(
            r#"{"environment":"production","original_app_version":"1.6.0","trial_started_at":null,"full_purchased":false,"signed_at":1700000000,"error":null}"#,
        )
        .unwrap_or_default();
        assert_eq!(with.signed_at, Some(1_700_000_000));
        let null = StoreStatus::from_json(r#"{"signed_at":null}"#).unwrap_or_default();
        assert_eq!(null.signed_at, None);
        let missing = StoreStatus::from_json(r#"{"environment":"production"}"#).unwrap_or_default();
        assert_eq!(missing.signed_at, None);
    }
}
