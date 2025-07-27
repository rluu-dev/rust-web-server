use std::sync::Arc;
use tokio::sync::Mutex;
use web_server::AppState;
use web_server::{HttpMethod, HttpServer, Server};
use web_server::{Middleware, auth_token_middleware, logging_middleware};
use web_server::{file_handler, json_handler, text_handler};

async fn register_middlewares(server: &Arc<Mutex<HttpServer>>) {
    let mut srv = server.lock().await;
    srv.register_middlewares(vec![
        Arc::new(|handler| logging_middleware(handler)) as Arc<Middleware<AppState>>,
        Arc::new(|handler| auth_token_middleware(handler)) as Arc<Middleware<AppState>>,
    ]);
}

async fn register_routes(server: &Arc<Mutex<HttpServer>>) {
    let mut srv = server.lock().await;
    srv.register(HttpMethod::POST, "/".to_string(), Arc::new(text_handler));
    srv.register(HttpMethod::GET, "/".to_string(), Arc::new(file_handler));
    srv.register(HttpMethod::PUT, "/".to_string(), Arc::new(json_handler));
    println!(
        "Here all the registered HTTP handlers: {:?}",
        srv.routes.keys()
    );
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:7878").await?;
    let server = Arc::new(Mutex::new(HttpServer::new()));

    register_middlewares(&server).await;
    register_routes(&server).await;

    loop {
        let (stream, _) = listener.accept().await?;
        let server = server.clone();

        tokio::spawn(async move {
            let srv = server.lock().await;
            if let Err(err) = srv.serve(stream).await {
                eprintln!("Error handling connection: {}", err);
            }
        });
    }
}
