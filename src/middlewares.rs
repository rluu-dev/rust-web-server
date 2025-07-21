use crate::{Handler, HttpRequest};
use std::sync::Arc;
use std::time::Instant;

/* Middleware types and helpers */
pub type Middleware = dyn Fn(Arc<Handler>) -> Arc<Handler> + Send + Sync;

pub fn apply_middlewares(handler: Arc<Handler>, middlewares: &[Arc<Middleware>]) -> Arc<Handler> {
    middlewares.iter().rev().fold(handler, |acc, mw| mw(acc))
}

/* App middleware implementations */

// logging_middleware logs key details about the request, including
// status code, elapsed time, and relevant path + params.
pub fn logging_middleware(handler: Arc<Handler>) -> Arc<Handler> {
    Arc::new(move |req: HttpRequest| {
        let start = Instant::now();
        let method = req.method.clone();
        let path = req.path.clone();
        let trace_id: String = req.id.clone();

        // Log request details as kv pairs
        println!(
            "method={} path={} protocol={} protocol_version={} query_params={:?} trace_id={}",
            &method,
            &path,
            req.protocol,
            req.protocol_version,
            req.query_params, // If too verbose, consider summarizing or skipping
            trace_id,
        );

        let res = handler(req);

        let elapsed = start.elapsed();

        // Log response details as kv pairs
        println!(
            "method={} path={} status_code={} elapsed_ms={} trace_id={}",
            &method,
            &path,
            res.status_code,
            elapsed.as_millis(),
            trace_id
        );

        res
    })
}

// auth_middleware handles very basic authentication.
pub fn auth_middleware(handler: Arc<Handler>) -> Arc<Handler> {
    Arc::new(move |req: HttpRequest| {
        let trace_id = req.id.clone();
        let path = req.path.clone();
        let method = req.method.clone();

        // Placeholder auth check
        println!(
            "method={} path={} trace_id={} auth=authorized",
            method, path, trace_id,
        );

        handler(req)
    })
}
