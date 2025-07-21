use crate::HttpParser;
use crate::ResponseData;
use crate::apply_middlewares;
use crate::{Handler, HttpMethod, HttpRequest, HttpResponse, Middleware};
use std::collections::HashMap;
use std::io::prelude::*;
use std::net::TcpStream;
use std::sync::Arc;
use uuid::Uuid;

// Server is the trait for anything that can server requests.
pub trait Server {
    fn serve(&self, stream: TcpStream) -> Result<(), Box<dyn std::error::Error>>;
}

#[derive(Clone)]
pub struct HttpServer {
    pub input_parser: HttpParser,
    pub routes: HashMap<String, Arc<Handler>>,
    pub middlewares: Vec<Arc<Middleware>>,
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

impl Server for HttpServer {
    fn serve(&self, mut stream: TcpStream) -> Result<(), Box<dyn std::error::Error>> {
        let mut buffer = [0; 8192];
        stream.read(&mut buffer)?;

        let req = self.input_parser.parse_request(&buffer);
        if let Ok(mut req_data) = req {
            // Assign ID for the request, so we can trace.
            req_data.id = Uuid::now_v7().to_string();
            let key = HttpServer::route_key(req_data.clone().method.into(), req_data.path.clone());
            if let Some(handler) = self.routes.get(&key) {
                let wrapped_handler = apply_middlewares(handler.clone(), &self.middlewares);
                let mut response = wrapped_handler(req_data.clone());
                response.protocol = req_data.protocol;
                response.protocol_version = req_data.protocol_version;
                if let Ok(res) = response.response_data() {
                    stream.write(res.as_bytes())?;
                    stream.flush()?;
                }
            } else {
                // Handles fallback case if nothing matches, then we want a default
                // not found page.
                let mut response = HttpResponse::default();
                response.protocol = req_data.protocol;
                response.protocol_version = req_data.protocol_version;
                response.status_code = 200;
                response.response_data = ResponseData::FILE {
                    file_name: String::from("./static/html/404.html"),
                };
                if let Ok(res) = response.response_data() {
                    stream.write(res.as_bytes())?;
                    stream.flush()?;
                }
            }
        } else {
            // TODO: more robust handling here to do if else if Err.
            println!("Failure to handle request.")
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
        handler: Box<dyn Fn(HttpRequest) -> HttpResponse + Send + Sync>,
    ) {
        self.routes
            .insert(HttpServer::route_key(method, path_pattern), handler.into());
    }

    pub fn register_middlewares(
        &mut self,
        middlewares: impl IntoIterator<Item = Arc<dyn Fn(Arc<Handler>) -> Arc<Handler> + Send + Sync>>,
    ) {
        for middleware in middlewares {
            self.middlewares.push(middleware);
        }
    }

    fn route_key(method: HttpMethod, path_pattern: String) -> String {
        format!("{} {}", method, path_pattern)
    }
}
