//! Keyset cursor pagination and validated page parameter bounds (Google AIP-158).

use crate::error::{AppError, AppResult};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::{Deserialize, Serialize};

/// Opaque cursor encoding `(sort_score, id)` for `O(log N)` keyset pagination over 10k+ repos.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeysetCursor {
    pub score: f64,
    pub id: i64,
}

impl KeysetCursor {
    pub fn parse(raw: &str) -> AppResult<Self> {
        Self::decode(raw).ok_or_else(|| AppError::Validation("Invalid pagination cursor".into()))
    }

    /// Encodes cursor into URL-safe base64 without padding.
    pub fn encode(&self) -> Option<String> {
        let json = serde_json::to_vec(self).ok()?;
        Some(URL_SAFE_NO_PAD.encode(json))
    }

    /// Decodes a client-supplied opaque cursor string, validating finite score & non-negative id.
    pub fn decode(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.len() > 256 {
            return None;
        }
        let bytes = URL_SAFE_NO_PAD.decode(trimmed).ok()?;
        let cursor: Self = serde_json::from_slice(&bytes).ok()?;
        if !cursor.score.is_finite() || cursor.id < 0 {
            return None;
        }
        Some(cursor)
    }
}

/// Validates pagination & `team_id` query parameters cleanly against declared OpenAPI bounds.
pub fn validate_query_bounds(
    limit: Option<i64>,
    offset: Option<i64>,
    team_id: Option<i64>,
    max_limit: usize,
) -> AppResult<()> {
    let max_l = (max_limit as i64).clamp(1, 1_000);
    if let Some(l) = limit {
        if l < 1 || l > max_l {
            return Err(AppError::Validation(format!(
                "Query parameter `limit` must be between 1 and {max_l}"
            )));
        }
    }
    if let Some(o) = offset {
        if !(0..=1_000_000).contains(&o) {
            return Err(AppError::Validation(
                "Query parameter `offset` must be between 0 and 1000000".to_string(),
            ));
        }
    }
    if let Some(tid) = team_id {
        if tid < 1 {
            return Err(AppError::Validation(
                "Query parameter `team_id` must be >= 1".to_string(),
            ));
        }
    }
    Ok(())
}

/// Clamps requested page size between `1` and `max_page_size`.
pub fn clamp_limit(requested: Option<i64>, default_limit: usize, max_limit: usize) -> i64 {
    match requested {
        Some(v) => v.clamp(1, max_limit as i64),
        None => default_limit.min(max_limit) as i64,
    }
}

/// Clamps requested offset to `[0, 1_000_000]` to prevent full-table skip abuse.
pub fn clamp_offset(requested: Option<i64>) -> i64 {
    requested.unwrap_or(0).clamp(0, 1_000_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_roundtrip_and_invalid_rejection() {
        let c = KeysetCursor {
            score: 92.4,
            id: 105,
        };
        let encoded = c.encode().unwrap();
        let decoded = KeysetCursor::decode(&encoded).unwrap();
        assert_eq!(decoded, c);

        assert!(KeysetCursor::decode("not-valid-base64!").is_none());
        let bad_id = URL_SAFE_NO_PAD.encode(br#"{"score":90.0,"id":-5}"#);
        assert!(KeysetCursor::decode(&bad_id).is_none());
    }

    #[test]
    fn validates_query_bounds_and_clamps() {
        assert!(validate_query_bounds(Some(50), Some(0), Some(1), 1000).is_ok());
        assert!(validate_query_bounds(Some(0), None, None, 1000).is_err());
        assert!(validate_query_bounds(None, Some(-1), None, 1000).is_err());
        assert!(validate_query_bounds(None, None, Some(0), 1000).is_err());
        assert_eq!(clamp_limit(Some(5000), 100, 1000), 1000);
        assert_eq!(clamp_offset(Some(-10)), 0);
    }

    #[test]
    fn invalid_cursor_shapes_and_overflow_are_rejected() {
        for raw in [
            r#"{}"#,
            r#"{"score":1e309,"id":1}"#,
            r#"{"score":1,"id":1.5}"#,
            r#"{"score":1,"id":9223372036854775808}"#,
            r#"{"score":"1","id":2}"#,
        ] {
            assert!(KeysetCursor::parse(&URL_SAFE_NO_PAD.encode(raw)).is_err());
        }
        assert!(KeysetCursor::parse(&"A".repeat(257)).is_err());
        let cursor = KeysetCursor {
            score: 100.0,
            id: i64::MAX,
        };
        assert_eq!(
            KeysetCursor::parse(&cursor.encode().unwrap()).unwrap(),
            cursor
        );
    }

    #[test]
    fn query_limits_respect_the_smaller_of_tenant_and_contract_caps() {
        assert!(validate_query_bounds(Some(50), Some(1_000_000), Some(1), 50).is_ok());
        assert!(validate_query_bounds(Some(51), None, None, 50).is_err());
        assert!(validate_query_bounds(Some(1001), None, None, 5000).is_err());
        assert!(validate_query_bounds(None, Some(1_000_001), None, 50).is_err());
    }
}
