use crate::HttpParser;
use crate::ResponseData;
use crate::apply_middlewares;
use crate::{Handler, HttpMethod, HttpResponse, Middleware};
use async_trait::async_trait;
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
pub struct AppState {
    pub version: u8,
    pub allowed_tokens: HashMap<String, bool>,
}

#[derive(Clone)]
pub struct HttpServer {
    pub input_parser: HttpParser,
    pub routes: HashMap<String, Arc<Handler<AppState>>>,
    pub middlewares: Vec<Arc<Middleware<AppState>>>,
}

impl HttpServer {
    pub fn new() -> Self {
        HttpServer {
            input_parser: HttpParser(),
            routes: HashMap::new(),
            middlewares: Vec::new(),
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
            let wrapped_handler = apply_middlewares(handler.clone(), &self.middlewares);

            let app_state = Arc::new(AppState {
                version: 1,
                allowed_tokens: HashMap::from([("<token>".into(), true)]),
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
    // register registers routes to handler functions.
    pub fn register(
        &mut self,
        method: HttpMethod,
        path_pattern: String,
        handler: Arc<Handler<AppState>>,
    ) {
        self.routes
            .insert(HttpServer::route_key(method, path_pattern), handler.into());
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

    fn route_key(method: HttpMethod, path_pattern: String) -> String {
        format!("{} {}", method, path_pattern)
    }
}
