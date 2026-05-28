use std::collections::BTreeMap;

use serde::Serialize;
use time::OffsetDateTime;

use crate::IndicatorStatus;

/// Top-level health classification for a probe response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ProbeStatus {
    Healthy,
    Unhealthy,
}

/// Per-indicator entry in a probe response body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "lowercase")]
pub(crate) enum IndicatorReport {
    Healthy,
    Unhealthy {
        reason: String,
        #[serde(with = "time::serde::rfc3339")]
        since: OffsetDateTime,
    },
    Pending,
}

impl From<IndicatorStatus> for IndicatorReport {
    fn from(value: IndicatorStatus) -> Self {
        match value {
            IndicatorStatus::Healthy => Self::Healthy,
            IndicatorStatus::Unhealthy { reason, since } => Self::Unhealthy {
                reason,
                since: since.into(),
            },
            IndicatorStatus::Pending => Self::Pending,
        }
    }
}

/// JSON body returned by every probe endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub(crate) struct ProbeResponse {
    status: ProbeStatus,
    indicators: BTreeMap<String, IndicatorReport>,
}

impl ProbeResponse {
    pub(crate) fn is_healthy(&self) -> bool {
        matches!(self.status, ProbeStatus::Healthy)
    }

    /// Builds a response from a sequence of named indicator snapshots.
    ///
    /// The top-level [`ProbeStatus`] is `Unhealthy` if any indicator is `Unhealthy` or
    /// `Pending`; otherwise `Healthy`.
    pub(crate) fn new<I>(indicators: I) -> Self
    where
        I: IntoIterator<Item = (String, IndicatorStatus)>,
    {
        let indicators: BTreeMap<String, IndicatorReport> = indicators
            .into_iter()
            .map(|(name, status)| (name, IndicatorReport::from(status)))
            .collect();
        let status = if indicators
            .values()
            .all(|report| matches!(report, IndicatorReport::Healthy))
        {
            ProbeStatus::Healthy
        } else {
            ProbeStatus::Unhealthy
        };
        Self { status, indicators }
    }
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use serde_json::json;
    use time::macros::datetime;

    use super::*;

    fn since() -> SystemTime {
        datetime!(2026-04-22 14:01:00 UTC).into()
    }

    #[test]
    fn all_healthy_indicators_serialize_with_top_level_healthy() {
        let response = ProbeResponse::new([
            ("backpressure".to_string(), IndicatorStatus::Healthy),
            ("overload".to_string(), IndicatorStatus::Healthy),
        ]);

        assert_eq!(
            serde_json::to_value(&response).unwrap(),
            json!({
                "status": "healthy",
                "indicators": {
                    "backpressure": { "status": "healthy" },
                    "overload":     { "status": "healthy" },
                }
            })
        );
    }

    #[test]
    fn unhealthy_indicator_serializes_with_reason_and_iso8601_since() {
        let response = ProbeResponse::new([
            (
                "backpressure".to_string(),
                IndicatorStatus::Unhealthy {
                    reason: "queue depth exceeded".to_string(),
                    since: since(),
                },
            ),
            ("overload".to_string(), IndicatorStatus::Healthy),
        ]);

        assert_eq!(
            serde_json::to_value(&response).unwrap(),
            json!({
                "status": "unhealthy",
                "indicators": {
                    "backpressure": {
                        "status": "unhealthy",
                        "reason": "queue depth exceeded",
                        "since":  "2026-04-22T14:01:00Z",
                    },
                    "overload": { "status": "healthy" },
                }
            })
        );
    }

    #[test]
    fn pending_indicator_drives_top_level_unhealthy() {
        let response = ProbeResponse::new([("init".to_string(), IndicatorStatus::Pending)]);

        assert_eq!(
            serde_json::to_value(&response).unwrap(),
            json!({
                "status": "unhealthy",
                "indicators": {
                    "init": { "status": "pending" }
                }
            })
        );
    }

    #[test]
    fn started_indicator_serializes_with_top_level_healthy() {
        let response = ProbeResponse::new([("init".to_string(), IndicatorStatus::Healthy)]);

        assert_eq!(
            serde_json::to_value(&response).unwrap(),
            json!({
                "status": "healthy",
                "indicators": {
                    "init": { "status": "healthy" }
                }
            })
        );
    }

    #[test]
    fn empty_indicator_set_is_healthy() {
        let response = ProbeResponse::new(std::iter::empty());

        assert_eq!(
            serde_json::to_value(&response).unwrap(),
            json!({ "status": "healthy", "indicators": {} })
        );
    }
}
