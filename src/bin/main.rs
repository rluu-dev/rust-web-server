use clap::Parser;
use log::{error, info};
use std::sync::Arc;
use std::collections::HashMap;
use web_server::{create_generic_pool, init_metrics, metrics_middleware, setup_app_logger, AppConfig, AppState};
use web_server::{HttpMethod, HttpServer};
use web_server::{Middleware, auth_token_middleware, logging_middleware};
use web_server::{file_handler, text_handler, metrics_handler, fast_handler};
use web_server::{HandlerType, HttpParser, to_async_handler, apply_middlewares, ResponseData, HttpResponse};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = AppConfig::parse();

    // Init the core dependencies for this app.
    init_metrics();
    setup_app_logger(args.verbose, args.log_dest, &args.log_file)?;
    let db_pool = create_generic_pool(&args.database_url).await?;
    let http_listener_location = format!("127.0.0.1:{}", args.port);
    let listener = tokio::net::TcpListener::bind(&http_listener_location).await?;
    
    // Build server once and extract needed data - NO MUTEX!
    let mut server = HttpServer::new(db_pool);
    register_middlewares_sync(&mut server);
    register_routes_sync(&mut server);
    
    // Create shared state that doesn't require mutex
    let routes = Arc::new(server.routes.clone());
    let middlewares = Arc::new(server.middlewares.clone());
    let parser = Arc::new(server.input_parser.clone());
    
    // Create AppState once and share it
    let app_state = Arc::new(AppState {
        version: 1,
        allowed_tokens: HashMap::from([("<token>".into(), true)]),
        db_pool: server.db_pool.clone(),
    });

    info!("Serving traffic on: http://{}", http_listener_location);

    // Serve data in a loop on different threads.
    loop {
        let (stream, _) = listener.accept().await?;
        let routes = routes.clone();
        let middlewares = middlewares.clone();
        let parser = parser.clone();
        let app_state = app_state.clone();

        tokio::spawn(async move {
            if let Err(err) = serve_request(stream, routes, middlewares, parser, app_state).await {
                error!("Error handling connection: {}", err);
            }
        });
    }
}

// Synchronous versions to avoid mutex
fn register_middlewares_sync(server: &mut HttpServer) {
    server.register_middlewares(vec![
        Arc::new(|handler| metrics_middleware(handler)) as Arc<Middleware<AppState>>,
        Arc::new(|handler| logging_middleware(handler)) as Arc<Middleware<AppState>>,
        Arc::new(|handler| auth_token_middleware(handler)) as Arc<Middleware<AppState>>,
    ]);
}

fn register_routes_sync(server: &mut HttpServer) {
    server.register_sync(
        HttpMethod::POST,
        "/".to_string(),
        Arc::new(|req, state| text_handler(req, state)),
    );
    server.register_async(HttpMethod::GET, "/".to_string(), Arc::new(file_handler));
    // TODO: put back the slower json_handler later.
    server.register_async(HttpMethod::PUT, "/".to_string(), Arc::new(fast_handler));
    server.register_async(HttpMethod::GET, "/metrics".to_string(), Arc::new(metrics_handler));
    println!(
        "Here all the registered HTTP handlers: {:?}",
        server.routes.keys()
    );
}

async fn serve_request(
    mut stream: tokio::net::TcpStream,
    routes: Arc<HashMap<String, HandlerType<AppState>>>,
    middlewares: Arc<Vec<Arc<Middleware<AppState>>>>,
    parser: Arc<HttpParser>,
    app_state: Arc<AppState>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync + 'static>> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use uuid::Uuid;

    let mut buffer = vec![0; 8192];
    stream.read(&mut buffer).await?;

    let mut req_data = parser
        .parse_request(&buffer)
        .map_err(|e| e as Box<dyn std::error::Error + Send + Sync + 'static>)?;
    req_data.id = Uuid::now_v7().to_string();

    let key = HttpServer::route_key(req_data.method.clone().into(), req_data.path.clone());

    if let Some(handler) = routes.get(&key) {
        let async_handler = to_async_handler(handler.clone());
        let wrapped_handler = apply_middlewares(async_handler, &middlewares);

        let response = wrapped_handler(req_data.clone(), app_state.clone()).await;

        let mut response = response;
        response.protocol = req_data.protocol;
        response.protocol_version = req_data.protocol_version;

        let res = response.response_data()?;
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
