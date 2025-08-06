use crate::{AppState, Handler, HttpRequest, HttpResponse};
use crate::{HTTP_REQUESTS_IN_FLIGHT, HTTP_REQUESTS_TOTAL, HTTP_REQUEST_DURATION_SECONDS, HTTP_RESPONSES_BY_STATUS};
use log::{error, info};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Instant;

/* Middleware types and helpers */
pub type Middleware<A> = dyn Fn(Arc<Handler<A>>) -> Arc<Handler<A>> + Send + Sync;

pub fn apply_middlewares<A: 'static>(
    handler: Arc<Handler<A>>,
    middlewares: &[Arc<Middleware<A>>],
) -> Arc<Handler<A>> {
    middlewares
        .iter()
        .fold(handler, |acc, middleware| middleware(acc.clone()))
}

/* App middleware implementations */

// Logs request + response metadata
pub fn logging_middleware(
    handler: Arc<
        dyn Fn(HttpRequest, Arc<AppState>) -> Pin<Box<dyn Future<Output = HttpResponse> + Send>>
            + Send
            + Sync,
    >,
) -> Arc<
    dyn Fn(HttpRequest, Arc<AppState>) -> Pin<Box<dyn Future<Output = HttpResponse> + Send>>
        + Send
        + Sync,
> {
    Arc::new(move |req, state| {
        let handler = handler.clone();
        let method = req.method.clone();
        let path = req.path.clone();
        let trace_id = req.id.clone();
        let protocol = req.protocol.clone();
        let protocol_version = req.protocol_version.clone();
        let query_params = req.query_params.clone();

        Box::pin(async move {
            let start = Instant::now();

            info!(
                "method={} path={} protocol={} protocol_version={} query_params={:?} trace_id={}",
                method, path, protocol, protocol_version, query_params, trace_id,
            );

            let res = handler(req, state.clone()).await;

            info!(
                "method={} path={} status_code={} elapsed_ms={} trace_id={}",
                method,
                path,
                res.status_code,
                start.elapsed().as_millis(),
                trace_id
            );

            res
        })
    })
}

// Collects Prometheus metrics for all requests
pub fn metrics_middleware(
    handler: Arc<
        dyn Fn(HttpRequest, Arc<AppState>) -> Pin<Box<dyn Future<Output = HttpResponse> + Send>>
            + Send
            + Sync,
    >,
) -> Arc<
    dyn Fn(HttpRequest, Arc<AppState>) -> Pin<Box<dyn Future<Output = HttpResponse> + Send>>
        + Send
        + Sync,
> {
    Arc::new(move |req, state| {
        let handler = handler.clone();

        Box::pin(async move {
            // Increment in-flight requests
            HTTP_REQUESTS_IN_FLIGHT.inc();
            
            // Start timer
            let start = Instant::now();
            
            // Increment total requests
            HTTP_REQUESTS_TOTAL.inc();
            
            // Call the next handler
            let response = handler(req, state).await;
            
            // Record metrics after response
            let duration = start.elapsed().as_secs_f64();
            HTTP_REQUEST_DURATION_SECONDS.observe(duration);
            
            // Record response status (you might want to use a CounterVec with status labels)
            HTTP_RESPONSES_BY_STATUS.inc();
            
            // Decrement in-flight requests
            HTTP_REQUESTS_IN_FLIGHT.dec();
            
            response
        })
    })
}

// Auth check
fn extract_token(input: &str) -> String {
    for (i, item) in input.split_whitespace().enumerate() {
        // The token is the second item.
        if i == 1 {
            return item.into();
        }
    }
    return "".into();
}

// Given that the whitelisted paths are not large, we can just search within a static
// array since the check will be fairly quick.
const AUTH_WHITELISTED_PATHS: [&str; 2] = ["/metrics", "/health"];

pub fn auth_token_middleware(handler: Arc<Handler<AppState>>) -> Arc<Handler<AppState>> {
    Arc::new(move |req: HttpRequest, state: Arc<AppState>| {
        let handler = handler.clone();
        if AUTH_WHITELISTED_PATHS.contains(&req.path.as_str()) {
            return handler(req, state);
        }

        // Clone all needed fields to avoid moving out of `req`
        let trace_id = req.id.clone();
        let path = req.path.clone();
        let method = req.method.clone();
        // We want to handle the cause that the authorization header can
        // come in either case.
        let auth_header = req
            .headers
            .additional_headers
            .get("Authorization")
            .or_else(|| req.headers.additional_headers.get("authorization"))
            .map(|s| s.as_str())
            .unwrap_or("")
            .to_string(); // clone the header string too

        Box::pin(async move {
            if auth_header.trim().is_empty() {
                error!("Auth header empty!");
                return HttpResponse::forbidden(
                    "Error: auth header empty! Please provide an 'Authorization' token.",
                );
            }

            let token = extract_token(&auth_header);
            if !state.allowed_tokens.contains_key(&token) {
                error!("Invalid auth header token!");
                return HttpResponse::forbidden(
                    "Error: auth header token invalid! Please provide a valid 'Authorization' token.",
                );
            }

            info!(
                "method={} path={} trace_id={} auth_header={} auth=authorized",
                method, path, trace_id, token
            );

            handler(req, state).await
        })
    })
}
