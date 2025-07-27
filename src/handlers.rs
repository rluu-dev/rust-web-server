use crate::{AppState, HttpRequest, HttpResponse, ResponseData};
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

pub type SyncHandler<AppState> = Arc<dyn Fn(HttpRequest, Arc<AppState>) -> HttpResponse + Send + Sync>;

#[derive(Clone)]
pub enum HandlerType<AppState> {
    Async(AsyncHandler<AppState>),
    Sync(SyncHandler<AppState>),
}

pub fn text_handler(
    _req: HttpRequest,
    app_state: Arc<AppState>,
) -> HttpResponse {
    println!("inside the text handler version: {}", app_state.version);

    let mut res = HttpResponse::default();
    res.status_code = 200;
    res.response_data = ResponseData::TEXT {
        text: "hello world this is a text handler".into(),
    };

    std::thread::sleep(std::time::Duration::from_secs(10));

    res
}


pub fn json_handler(
    req: HttpRequest,
    _: Arc<AppState>,
) -> Pin<Box<dyn std::future::Future<Output = HttpResponse> + Send>> {
    let mut res = HttpResponse::default();
    println!("{:?}", req.body);
    res.status_code = 201;
    res.response_data = ResponseData::JSON {
        body: br#"{"message": "Hello, world!", "status": "success"}"#.into(),
    };
    Box::pin(ready(res))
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
