//! Per-process limits. Only socket addresses and verified identities are trusted.
use crate::{
    api::AppState,
    application::ports::CallerContext,
    error::{AppError, AppResult},
    infrastructure::observability::HttpLabels,
};
use axum::{
    extract::{ConnectInfo, MatchedPath, Request},
    http::{header, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::Instant,
};
use tokio::sync::Semaphore;
#[derive(Clone)]
pub struct Admission {
    limit: u64,
    window: Arc<Mutex<(Instant, HashMap<String, u64>)>>,
    body: Arc<Semaphore>,
    capacity: u32,
}
impl Admission {
    pub fn new(limit: u64, capacity: usize) -> Self {
        let capacity = capacity.clamp(8, 256) as u32;
        Self {
            limit,
            window: Arc::new(Mutex::new((Instant::now(), HashMap::new()))),
            body: Arc::new(Semaphore::new(capacity as usize)),
            capacity,
        }
    }
    fn take(&self, key: String, limit: u64) -> AppResult<()> {
        let mut lock = self.window.lock().map_err(|_| AppError::RateLimited)?;
        if lock.0.elapsed().as_secs() > 0 {
            lock.0 = Instant::now();
            lock.1.clear();
        }
        if lock.1.len() >= 50000 && !lock.1.contains_key(&key) {
            return Err(AppError::RateLimited);
        }
        let n = lock.1.entry(key).or_default();
        if *n >= limit {
            return Err(AppError::RateLimited);
        }
        *n += 1;
        Ok(())
    }
    pub fn authenticated(&self, c: &CallerContext) -> AppResult<()> {
        self.take(format!("org:{}", c.org_slug), self.limit)?;
        self.take(
            format!("user:{}:{:?}", c.org_slug, c.key_id.or(c.user_id)),
            self.limit,
        )
    }
}

fn accept_origin(request: &mut Request, expected: &str) -> bool {
    use subtle::ConstantTimeEq;
    let token = request.headers_mut().remove("x-ecoscan-origin");
    token.is_some_and(|v| bool::from(expected.as_bytes().ct_eq(v.as_bytes())))
        || (request.method() == Method::GET && request.uri().path() == "/healthz")
}

pub async fn handle(
    axum::extract::State(state): axum::extract::State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    if state
        .config
        .origin_token
        .as_ref()
        .is_some_and(|expected| !accept_origin(&mut request, expected))
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let start = Instant::now();
    let path = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", |v| v.as_str())
        .to_string();
    let method = match *request.method() {
        Method::GET
        | Method::POST
        | Method::PATCH
        | Method::DELETE
        | Method::PUT
        | Method::OPTIONS => request.method().to_string(),
        _ => "OTHER".into(),
    };
    let a = &state.admission;
    let id = request
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    crate::error::REQUEST_ID
        .scope(id, async {
            let result: AppResult<Response> = async {
                if let Some(addr) = request.extensions().get::<ConnectInfo<SocketAddr>>() {
                    if path.starts_with("/api/") {
                        a.take(format!("ip:{}", addr.0.ip()), a.limit)?;
                        if matches!(
                            path.as_str(),
                            "/api/v1/auth/recover" | "/api/v1/auth/login" | "/api/v1/auth/register"
                        ) {
                            a.take(format!("login:{}", addr.0.ip()), a.limit.min(30))?;
                        }
                    }
                }
                let _permit = if method == "POST"
                    && matches!(
                        path.as_str(),
                        "/api/v1/scans"
                            | "/api/v1/scans/batch"
                            | "/api/v1/scan-jobs"
                            | "/api/v1/integrations/gcp/pubsub"
                    ) {
                    let weight = request
                        .headers()
                        .get(header::CONTENT_LENGTH)
                        .and_then(|v| v.to_str().ok()?.parse::<u64>().ok())
                        .map_or(a.capacity, |n| {
                            n.div_ceil(1 << 20).clamp(1, a.capacity.into()) as u32
                        });
                    Some(
                        a.body
                            .try_acquire_many(weight)
                            .map_err(|_| AppError::RateLimited)?,
                    )
                } else {
                    None
                };
                Ok(next.run(request).await)
            }
            .await;
            let mut response = result.unwrap_or_else(IntoResponse::into_response);
            if matches!(
                response.status(),
                StatusCode::TOO_MANY_REQUESTS | StatusCode::SERVICE_UNAVAILABLE
            ) {
                response
                    .headers_mut()
                    .insert(header::RETRY_AFTER, HeaderValue::from_static("1"));
            }
            let labels = HttpLabels {
                method,
                path,
                status: response.status().as_u16(),
            };
            state
                .metrics
                .http_requests_total
                .get_or_create(&labels)
                .inc();
            state
                .metrics
                .latency
                .get_or_create(&labels)
                .observe(start.elapsed().as_secs_f64());
            response
        })
        .await
}
#[test]
fn quotas_bound_single_id_and_tenant_independently() {
    let gate = Admission::new(1, 8);
    assert!(gate.take("tenant".into(), 1).is_ok());
    assert!(gate.take("tenant".into(), 1).is_err());
    assert!(gate.take("other".into(), 1).is_ok());
}

#[cfg(test)]
mod edge_tests {
    use super::*;

    #[test]
    fn protects_application_paths_and_consumes_header() {
        let mut req = Request::new(axum::body::Body::empty());
        assert!(!accept_origin(&mut req, "expected"));
        req.headers_mut()
            .insert("x-ecoscan-origin", HeaderValue::from_static("spoofed"));
        assert!(!accept_origin(&mut req, "expected"));
        req.headers_mut()
            .insert("x-ecoscan-origin", HeaderValue::from_static("expected"));
        assert!(accept_origin(&mut req, "expected"));
        assert!(!req.headers().contains_key("x-ecoscan-origin"));
        *req.uri_mut() = axum::http::Uri::from_static("/healthz");
        assert!(accept_origin(&mut req, "expected"));
        *req.method_mut() = Method::POST;
        assert!(!accept_origin(&mut req, "expected"));
    }
}
