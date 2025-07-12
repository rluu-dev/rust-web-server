use std::fs;
use std::net::TcpListener;
use std::net::TcpStream;
use std::io::prelude::*;
use std::thread;
use std::time::{SystemTime, Duration};
use web_server::HttpParser;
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
            input_parser: HttpParser()
         }
    }
}

impl Handler for HttpHandler {
    fn handle_connection(&self, mut stream: TcpStream) -> Result<(), Box<dyn std::error::Error>> {
        let start_time = SystemTime::now();
        let mut buffer = [0; 8192];
        stream.read(&mut buffer)?;

        let req  =self.input_parser.parse_request(&buffer);
        println!("{:?}", req);
    
        let get = b"GET / HTTP/1.1\r\n";
        let (status_line, filename) = 
        if buffer.starts_with(get) {
            ("HTTP/1.1 200 OK", "./static/html/index.html")
        } else {
            // Slow operation.
            // TODO: take this out and add in a config to trigger this test delay knob.
            thread::sleep(Duration::from_secs(10));
            ("HTTP/1.1 404 NOT FOUND", "./static/html/404.html")
        };
    
        let contents = fs::read_to_string(filename)?;
        let response = format!("{}\r\nContent-Length: {}\r\n\r\n{}", status_line, contents.len(), contents);
        stream.write(response.as_bytes())?;
        stream.flush()?;
        if let Ok(elapsed) = start_time.elapsed() {
            println!("handled request in {}ms", elapsed.as_millis());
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
