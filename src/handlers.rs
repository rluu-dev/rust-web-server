use crate::{AppState, HttpRequest, HttpResponse, ResponseData};
use crate::metrics::gather_metrics;
use sqlx::FromRow;
use std::future::Future;
use std::future::ready;
use std::pin::Pin;
use std::sync::Arc;

// Handler is a convenience type to wrap around handler functions.
// It generalizes over an Arc<A> type which is the app state.
pub type Handler<A> =
    dyn Fn(HttpRequest, Arc<A>) -> Pin<Box<dyn Future<Output = HttpResponse> + Send>> + Send + Sync;

pub type AsyncHandler<AppState> = Arc<
    dyn Fn(
            HttpRequest,
            Arc<AppState>,
        ) -> Pin<Box<dyn Future<Output = HttpResponse> + Send + 'static>>
        + Send
        + Sync,
>;

pub type SyncHandler<AppState> =
    Arc<dyn Fn(HttpRequest, Arc<AppState>) -> HttpResponse + Send + Sync>;

#[derive(Clone)]
pub enum HandlerType<AppState> {
    Async(AsyncHandler<AppState>),
    Sync(SyncHandler<AppState>),
}

pub fn text_handler(_req: HttpRequest, app_state: Arc<AppState>) -> HttpResponse {
    log::info!("inside the text handler version: {}", app_state.version);

    let mut res = HttpResponse::default();
    res.status_code = 200;
    res.response_data = ResponseData::TEXT {
        text: "hello world this is a text handler".into(),
    };

    std::thread::sleep(std::time::Duration::from_secs(10));

    res
}

#[derive(FromRow, serde::Serialize)]
struct User {
    id: i32,
    name: String,
    email: String,
}

pub fn json_handler(
    _: HttpRequest,
    state: Arc<AppState>,
) -> Pin<Box<dyn std::future::Future<Output = HttpResponse> + Send>> {
    Box::pin(async move {
        let users: Vec<User> = match sqlx::query_as::<_, User>("SELECT * FROM users")
            .fetch_all(&state.db_pool)
            .await
        {
            Ok(users) => users,
            Err(e) => {
                log::error!("DB query failed: {}", e);
                let mut res = HttpResponse::default();
                res.status_code = 500;
                
                let error_response = serde_json::json!({
                    "error": format!("DB query failed: {}", e)
                });
                
                res.response_data = ResponseData::JSON {
                    body: serde_json::to_vec(&error_response).unwrap_or_else(|_| b"{}".to_vec()),
                };
                return res;
            }
        };

        let json = match serde_json::to_vec(&users) {
            Ok(body) => body,
            Err(_) => {
                let error_obj = serde_json::json!({"error": "Failed to serialize response"});
                serde_json::to_vec(&error_obj).unwrap_or_else(|_| b"{}".to_vec())
            }
        };

        let mut res = HttpResponse::default();
        res.status_code = 200;
        res.response_data = ResponseData::JSON { body: json };
        res
    })
}

pub fn file_handler(
    _: HttpRequest,
    _: Arc<AppState>,
) -> Pin<Box<dyn std::future::Future<Output = HttpResponse> + Send>> {
    let mut res = HttpResponse::default();
    res.status_code = 200;
    res.response_data = ResponseData::FILE {
        file_name: "./static/html/index.html".into(),
    };
    Box::pin(ready(res))
}

// metrics_handler is the route that surfaces all the metrics from the
// Prometheus registry in a way that is scrape-able by Prometheus.
pub fn metrics_handler(
    _req: HttpRequest,
    _state: Arc<AppState>,
) -> Pin<Box<dyn std::future::Future<Output = HttpResponse> + Send>> {
    Box::pin(async move {
        match gather_metrics() {
            Ok(metrics) => HttpResponse {
                status_code: 200,
                response_data: ResponseData::TEXT { text: metrics.into() },
                ..Default::default()
            },
            Err(_) => HttpResponse {
                status_code: 500,
                response_data: ResponseData::TEXT { 
                    text: "Error gathering metrics".into() 
                },
                ..Default::default()
            }
        }
    })
}

pub fn fast_handler(
    _: HttpRequest,
    _: Arc<AppState>,
) -> Pin<Box<dyn std::future::Future<Output = HttpResponse> + Send>> {
    Box::pin(async move {
        let mut res = HttpResponse::default();
        res.status_code = 200;
        res.response_data = ResponseData::TEXT {
            text: "fast response".into(),
        };
        res
    })
}
