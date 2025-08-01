use clap::Parser;
use log::{error, info};
use std::sync::Arc;
use tokio::sync::Mutex;
use web_server::{AppConfig, AppState, create_generic_pool, setup_app_logger};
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
    srv.register_sync(
        HttpMethod::POST,
        "/".to_string(),
        Arc::new(|req, state| text_handler(req, state)),
    );
    srv.register_async(HttpMethod::GET, "/".to_string(), Arc::new(file_handler));
    srv.register_async(HttpMethod::PUT, "/".to_string(), Arc::new(json_handler));
    println!(
        "Here all the registered HTTP handlers: {:?}",
        srv.routes.keys()
    );
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = AppConfig::parse();

    setup_app_logger(args.verbose, args.log_dest, &args.log_file)?;
    let db_pool = create_generic_pool(&args.database_url).await?;
    let http_listener_location = format!("127.0.0.1:{}", args.port);
    let listener = tokio::net::TcpListener::bind(&http_listener_location).await?;
    let server = Arc::new(Mutex::new(HttpServer::new(db_pool)));

    info!("Serving traffic on: http://{}", http_listener_location);

    register_middlewares(&server).await;
    register_routes(&server).await;

    loop {
        let (stream, _) = listener.accept().await?;
        let server = server.clone();

        tokio::spawn(async move {
            // Acquire lock briefly, clone needed data, then drop lock.
            // We should not hold onto the lock longer than where we need to
            // access the critical section, otherwise we will block indefinitely.
            // By doing the clone server while holding the mutex, we only have contention
            // at that one point and the action it undergoes is fast.
            let cloned_server = {
                let srv = server.lock().await;
                srv.clone() // or clone just the routes/middlewares
            };

            if let Err(err) = cloned_server.serve(stream).await {
                error!("Error handling connection: {}", err);
            }
        });
    }
}
