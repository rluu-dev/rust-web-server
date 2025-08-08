use crate::HttpParser;
use crate::ResponseData;
use crate::apply_middlewares;
use crate::{AsyncHandler, HandlerType, HttpRequest, SyncHandler};
use crate::{Handler, HttpMethod, HttpResponse, Middleware};
use async_trait::async_trait;
use sqlx::AnyPool;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

// Server is the trait for anything that can server requests.#[async_trait::async_trait]
#[async_trait]
pub trait Server: Send + Sync {
    async fn serve(
        &self,
        stream: tokio::net::TcpStream,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>>;
}

// AppState holds the thread safe application state that we pass to all the
// threads. This should be designed with thread safety in mind.
// You can put DB conns, cache conns, and any other shared state here.
#[derive(Clone)]
pub struct AppState {
    pub version: u8,
    pub allowed_tokens: HashMap<String, bool>,
    pub db_pool: AnyPool,
}

#[derive(Clone)]
pub struct HttpServer {
    pub input_parser: HttpParser,
    pub routes: HashMap<String, HandlerType<AppState>>,
    pub middlewares: Vec<Arc<Middleware<AppState>>>,
    pub db_pool: AnyPool,
}

impl HttpServer {
    pub fn new(db_pool: AnyPool) -> Self {
        HttpServer {
            input_parser: HttpParser(),
            routes: HashMap::new(),
            middlewares: Vec::new(),
            db_pool: db_pool,
        }
    }
}

#[async_trait]
impl Server for HttpServer {
    async fn serve(
        &self,
        mut stream: tokio::net::TcpStream,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let mut buffer = vec![0; 8192];
        stream.read(&mut buffer).await?;

        let mut req_data = self
            .input_parser
            .parse_request(&buffer)
            .map_err(|e| e as Box<dyn std::error::Error + Send + Sync + 'static>)?;
        req_data.id = Uuid::now_v7().to_string();

        let key = HttpServer::route_key(req_data.method.clone().into(), req_data.path.clone());

        if let Some(handler) = self.routes.get(&key) {
            let async_handler = to_async_handler(handler.clone());
            let wrapped_handler = apply_middlewares(async_handler, &self.middlewares);

            let app_state = Arc::new(AppState {
                version: 1,
                allowed_tokens: HashMap::from([("<token>".into(), true)]),
                db_pool: self.db_pool.clone(),
            });

            let response = wrapped_handler(req_data.clone(), app_state).await;

            let mut response = response;
            response.protocol = req_data.protocol;
            response.protocol_version = req_data.protocol_version;

            let res = response.response_data()?; // early return on error
            stream.write_all(res.as_bytes()).await?;
            stream.flush().await?;
        } else {
            let mut response = HttpResponse::default();
            response.protocol = req_data.protocol;
            response.protocol_version = req_data.protocol_version;
            response.status_code = 404;
            response.response_data = ResponseData::FILE {
                file_name: "./static/html/404.html".into(),
            };

            let res = response.response_data()?;
            stream.write_all(res.as_bytes()).await?;
            stream.flush().await?;
        }

        Ok(())
    }
}

impl HttpServer {
    // register_async registers async handlers.
    pub fn register_async(
        &mut self,
        method: HttpMethod,
        path: String,
        handler: AsyncHandler<AppState>,
    ) {
        self.routes.insert(
            HttpServer::route_key(method, path),
            HandlerType::Async(handler),
        );
    }

    // register_sync registers sync handlers.
    pub fn register_sync(
        &mut self,
        method: HttpMethod,
        path: String,
        handler: SyncHandler<AppState>,
    ) {
        self.routes.insert(
            HttpServer::route_key(method, path),
            HandlerType::Sync(handler),
        );
    }

    pub fn register_middlewares(
        &mut self,
        middlewares: impl IntoIterator<
            Item = Arc<dyn Fn(Arc<Handler<AppState>>) -> Arc<Handler<AppState>> + Send + Sync>,
        >,
    ) {
        for middleware in middlewares {
            self.middlewares.push(middleware);
        }
    }

    pub fn route_key(method: HttpMethod, path_pattern: String) -> String {
        format!("{} {}", method, path_pattern)
    }
}

// Wrap the handler with middleware, ensuring compatibility with both sync and async handlers.
//
// The `to_async_handler` function ensures that synchronous handlers are executed safely without
// blocking the async runtime. It does this by detecting sync handlers and internally wrapping
// their execution inside `tokio::task::spawn_blocking`, which offloads them to a separate
// thread pool dedicated to blocking operations.
//
// As a result, we can treat all handlers as `async` at the interface level, and safely compose
// middleware on top of them without worrying about blocking the core Tokio worker threads.
//
// This pattern provides a unified interface for handler execution, while maintaining efficiency
// and correctness across both sync and async use cases.
pub fn to_async_handler<A: Send + Sync + 'static>(handler: HandlerType<A>) -> AsyncHandler<A> {
    match handler {
        HandlerType::Async(h) => h,
        HandlerType::Sync(sync_h) => Arc::new(move |req: HttpRequest, state: Arc<A>| {
            let sync_h = sync_h.clone();
            let req = req.clone();
            let state = state.clone();
            Box::pin(async move {
                tokio::task::spawn_blocking(move || (sync_h)(req, state))
                    .await
                    .expect("sync handler panicked")
            })
        }),
    }
}
