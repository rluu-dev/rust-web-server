use crate::{AppState, Handler, HttpRequest};
use std::sync::Arc;
use std::time::Instant;

/* Middleware types and helpers */
pub type Middleware<A> = dyn Fn(Arc<Handler<A>>) -> Arc<Handler<A>> + Send + Sync;

pub fn apply_middlewares<A>(
    handler: Arc<Handler<A>>,
    middlewares: &[Arc<Middleware<A>>],
) -> Arc<Handler<A>>
where
    A: Send + Sync + 'static,
{
    middlewares.iter().rev().fold(handler, |acc, mw| mw(acc))
}

/* App middleware implementations */

// Logs request + response metadata
pub fn logging_middleware(handler: Arc<Handler<AppState>>) -> Arc<Handler<AppState>> {
    Arc::new(move |req: HttpRequest, state: Arc<AppState>| {
        let start = Instant::now();
        let method = req.method.clone();
        let path = req.path.clone();
        let trace_id = req.id.clone();

        println!(
            "method={} path={} protocol={} protocol_version={} query_params={:?} trace_id={}",
            &method, &path, req.protocol, req.protocol_version, req.query_params, trace_id,
        );

        let res = handler(req, state.clone());

        println!(
            "method={} path={} status_code={} elapsed_ms={} trace_id={}",
            &method,
            &path,
            res.status_code,
            start.elapsed().as_millis(),
            trace_id
        );

        res
    })
}

// Auth check
pub fn auth_middleware(handler: Arc<Handler<AppState>>) -> Arc<Handler<AppState>> {
    Arc::new(move |req: HttpRequest, state: Arc<AppState>| {
        let trace_id = req.id.clone();
        let path = req.path.clone();
        let method = req.method.clone();

        // Here you could inspect state for real auth logic
        println!(
            "method={} path={} trace_id={} auth=authorized",
            method, path, trace_id,
        );

        handler(req, state)
    })
}
