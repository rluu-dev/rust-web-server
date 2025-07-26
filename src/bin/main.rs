use std::net::TcpListener;
use std::sync::Arc;
use std::sync::Mutex;
use web_server::AppState;
use web_server::ThreadPool;
use web_server::{HttpMethod, HttpServer, Server};
use web_server::{Middleware, auth_token_middleware, logging_middleware};
use web_server::{file_handler, json_handler, text_handler};

// register_middlewares registers all the middlewares in order
// of how they should be applied.
fn register_middlewares(server: &Arc<Mutex<HttpServer>>) -> () {
    server.lock().unwrap().register_middlewares(vec![
        Arc::new(|handler| logging_middleware(handler)) as Arc<Middleware<AppState>>,
        Arc::new(|handler| auth_token_middleware(handler)) as Arc<Middleware<AppState>>,
    ]);
}

// register_routes registers all routes to their relevant handlers
// which live in the the handlers.rs file.
fn register_routes(server: &Arc<Mutex<HttpServer>>) -> () {
    // Register all the routes.
    server
        .lock()
        .unwrap()
        .register(HttpMethod::POST, "/".to_string(), Arc::new(text_handler));
    server
        .lock()
        .unwrap()
        .register(HttpMethod::GET, "/".to_string(), Arc::new(file_handler));
    server
        .lock()
        .unwrap()
        .register(HttpMethod::PUT, "/".to_string(), Arc::new(json_handler));
    println!(
        "Here all the registered HTTP handlers: {:?}",
        server.lock().unwrap().routes.keys()
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:7878")?;
    let pool = ThreadPool::new(4);
    let server = Arc::new(Mutex::new(HttpServer::new()));

    register_middlewares(&server);
    register_routes(&server);

    for stream in listener.incoming() {
        let stream = stream.unwrap();
        let server = server.clone();

        pool.execute(move || {
            if let Err(err) = server.lock().unwrap().serve(stream) {
                println!("Error handling conn: {}", err.to_string())
            }
        });
    }
    Ok(())
}
