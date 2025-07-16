use std::collections::HashMap;
use std::fmt;
use std::io::prelude::*;
use std::net::TcpListener;
use std::net::TcpStream;
use std::sync::Arc;
use std::time::{SystemTime};
use web_server::HttpParser;
use web_server::{HttpResponse, HttpRequest};
use std::sync::Mutex;
use web_server::ResponseData;
use web_server::ThreadPool;

// Handler is the trait for anything that can handle a connection.
pub trait Server {
    fn serve(&self, stream: TcpStream) -> Result<(), Box<dyn std::error::Error>>;
}

#[derive(Clone)]
pub struct HttpServer {
    input_parser: HttpParser,
    routes: HashMap<String, Arc<dyn Fn(HttpRequest) -> HttpResponse + Send + Sync>>,
}

impl HttpServer {
    fn new() -> Self {
        HttpServer {
            input_parser: HttpParser(),
            routes: HashMap::new()
        }
    }
}

impl Server for HttpServer {
    fn serve(&self, mut stream: TcpStream) -> Result<(), Box<dyn std::error::Error>> {
        let start_time = SystemTime::now();
        let mut buffer = [0; 8192];
        stream.read(&mut buffer)?;

        let req = self.input_parser.parse_request(&buffer);
        println!("{:?}", req);

        let mut response = HttpResponse::default();
        if let Ok(req_data) = req {
            response.protocol = req_data.protocol;
            response.protocol_version = req_data.protocol_version;
        }

        let get = b"GET / HTTP/1.1\r\n";
        let post = b"POST / HTTP/1.1\r\n";
        let put = b"PUT / HTTP/1.1\r\n";

        if buffer.starts_with(get) {
            response.status_code = 200;
            response.response_data = ResponseData::FILE {
                file_name: String::from("./static/html/index.html"),
            };
        } else if buffer.starts_with(post) {
            response.status_code = 201;
            response.response_data = ResponseData::TEXT {
                text: "Hello world\n".into(),
            };
        } else if buffer.starts_with(put) {
            response.status_code = 200;
            // The b marks it as a bytestring
            // The r marks it as a raw string literal
            // Together this is a raw string literal in bytes format
            response.response_data = ResponseData::JSON {
                body: br#"{"message": "Hello, world!", "status": "success"}"#.into(),
            };
        } else {
            response.status_code = 404;
            response.response_data = ResponseData::FILE {
                file_name: String::from("./static/html/404.html"),
            };
        };

        if let Ok(res) = response.response_data() {
            stream.write(res.as_bytes())?;
            stream.flush()?;
            if let Ok(elapsed) = start_time.elapsed() {
                println!("handled request in {}ms", elapsed.as_millis());
            }
        }
        Ok(())
    }
}

#[derive(Debug)]
pub enum HttpMethod {
    UNKNOWN,
    GET,
    POST,
    PUT,
    PATCH,
    DELETE
}

impl fmt::Display for HttpMethod {
    // Implements the stringified version of these enums.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let method_str = match self {
            HttpMethod::GET => "GET",
            HttpMethod::POST => "POST",
            HttpMethod::PUT => "PUT",
            HttpMethod::PATCH => "PATCH",
            HttpMethod::DELETE => "DELETE",
            _ => "UNKNOWN"
        };
        write!(f, "{}", method_str)
    }
}

impl From<String> for HttpMethod {
    fn from(method: String) -> Self { 
        match method.to_uppercase().as_str() {
            "GET" => HttpMethod::GET,
            "POST" => HttpMethod::POST,
            "PUT" => HttpMethod::PUT,
            "PATCH" => HttpMethod::PATCH,
            "DELETE" => HttpMethod::DELETE,
            _ => HttpMethod::UNKNOWN
        }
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
       self.routes.insert(HttpServer::route_key(method, path_pattern), handler.into());
    }

    fn route_key(method: HttpMethod, path_pattern: String) -> String {
        format!("{} {}", method, path_pattern)
    }
}

fn text_handler(req: HttpRequest) -> HttpResponse {
    println!("inside the text handler");
    let mut res = HttpResponse::default();
    res.status_code = 200;
    res.response_data = ResponseData::TEXT { text: "hello world this is a text handler".into() };
    res
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:7878")?;
    let pool = ThreadPool::new(4);
    let server = Arc::new(Mutex::new(HttpServer::new()));
    
    // Register all the routes.
    server.lock().unwrap().register(HttpMethod::GET, "/".to_string(), Box::new(text_handler));
    println!("Here all the registered HTTP handlers: {:?}", server.lock().unwrap().routes.keys());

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
