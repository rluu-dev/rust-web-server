use std::fs;
use std::io::prelude::*;
use std::net::TcpListener;
use std::net::TcpStream;
use std::thread;
use std::time::{Duration, SystemTime};
use web_server::HttpParser;
use web_server::HttpResponse;
use web_server::ResponseData;
use web_server::ThreadPool;

// Handler is the trait for anything that can handle a connection.
pub trait Handler {
    fn handle_connection(&self, stream: TcpStream) -> Result<(), Box<dyn std::error::Error>>;
}

#[derive(Clone, Copy)]
pub struct HttpHandler {
    input_parser: HttpParser,
}

impl HttpHandler {
    fn new() -> Self {
        HttpHandler {
            input_parser: HttpParser(),
        }
    }
}

impl Handler for HttpHandler {
    fn handle_connection(&self, mut stream: TcpStream) -> Result<(), Box<dyn std::error::Error>> {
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:7878")?;
    let pool = ThreadPool::new(4);
    let handler = HttpHandler::new();

    for stream in listener.incoming() {
        let stream = stream.unwrap();
        pool.execute(move || {
            if let Err(err) = handler.handle_connection(stream) {
                println!("Error handling conn: {}", err.to_string())
            }
        });
    }
    Ok(())
}
