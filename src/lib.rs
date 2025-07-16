use std::{
    default,
    error::Error,
    fs,
    sync::{Arc, Mutex, mpsc},
    thread,
};

mod handlers;
pub use handlers::*; 

/**
 * Async workers
 */
pub struct Worker {
    id: usize,
    thread: Option<thread::JoinHandle<()>>,
}

impl Worker {
    fn new(id: usize, receiver: Arc<Mutex<mpsc::Receiver<Message>>>) -> Worker {
        let thread = thread::spawn(move || {
            loop {
                let message = receiver.lock().unwrap().recv().unwrap();
                match message {
                    Message::NewJob(job) => {
                        println!("Worker {} got a job and is executing...", id);
                        job();
                    }
                    Message::Terminate => {
                        println!("Worker {} is now terminating.", id);
                        break;
                    }
                }
            }
        });
        Worker {
            id: id,
            thread: Some(thread),
        }
    }
}

type Job = Box<dyn FnOnce() + Send + 'static>;

enum Message {
    NewJob(Job),
    Terminate,
}

pub struct ThreadPool {
    workers: Vec<Worker>,
    sender: mpsc::Sender<Message>,
}

impl Drop for ThreadPool {
    fn drop(&mut self) {
        // Sends the terminate message to all workers so that
        // they exit their respective threads.
        for _ in &self.workers {
            self.sender.send(Message::Terminate).unwrap();
        }

        // This makes it so that we join and wait for completion of threads,
        // and then shut down.
        for worker in &mut self.workers {
            println!("Shutting down worker {}", worker.id);
            if let Some(thread) = worker.thread.take() {
                thread.join().unwrap();
            }
        }
    }
}

impl ThreadPool {
    // # Panics
    pub fn new(size: usize) -> Self {
        assert!(size > 0);
        let (tx, rx) = mpsc::channel();
        let receiver = Arc::new(Mutex::new(rx));

        let mut workers = Vec::with_capacity(size);
        for id in 0..size {
            workers.push(Worker::new(id, Arc::clone(&receiver)));
        }
        ThreadPool {
            workers,
            sender: tx,
        }
    }

    pub fn execute<F>(&self, f: F)
    where
        F: FnOnce() + Send + 'static,
    {
        let job = Box::new(f);
        self.sender.send(Message::NewJob(job)).unwrap();
    }
}

/* Input parser */

#[derive(Debug, Default, Clone)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub protocol: String,
    pub protocol_version: String,
    pub headers: HttpRequestHeaders,
    pub body: serde_json::Value,
}

#[derive(Debug, Default, Clone)]
pub struct HttpRequestHeaders {
    host: String,
    connection: String,
    content_type: String,
    accepted_encodings: Vec<String>,
}

#[derive(Clone, Copy)]
pub struct HttpParser();

impl HttpParser {
    pub fn new() -> Self {
        HttpParser()
    }

    // TODO: add in ability to parse body as varied types.
    pub fn parse_request(&self, buf: &[u8]) -> Result<HttpRequest, String> {
        let data_str = String::from_utf8_lossy(&buf);
        println!("{}", data_str);
        let mut req = HttpRequest::default();

        // Parse the headers.
        for line in data_str.split("\r\n") {
            if line.is_empty() {
                println!("End of headers");
                break;
            }
            println!("Line: {}", line);
            if line.contains("HTTP") {
                let mut protocol_line = line.split_whitespace();
                if let Some(method) = protocol_line.next() {
                    req.method = method.to_string();
                }

                if let Some(path) = protocol_line.next() {
                    req.path = path.to_string();
                }

                if let Some(version) = protocol_line.next() {
                    let version = version.split_once("/");
                    if let Some(version_data) = version {
                        req.protocol = version_data.0.to_string();
                        req.protocol_version = version_data.1.to_string();
                    }
                }
            } else if line.contains("Host:") {
                let host_data = line.split_once(":");
                if let Some(host_parts) = host_data {
                    req.headers.host = host_parts.1.trim().to_string();
                }
            } else if line.contains("Content-Type:") {
                let data = line.split_once(":");
                if let Some(parts) = data {
                    req.headers.content_type = parts.1.trim().to_string();
                }
            } else if line.contains("Connection:") {
                let data = line.split_once(":");
                if let Some(parts) = data {
                    req.headers.connection = parts.1.trim().to_string();
                }
            } else if line.contains("Accept-Encoding:") {
                let data = line.split_once(":");
                if let Some(parts) = data {
                    req.headers.accepted_encodings = parts
                        .1
                        .trim()
                        .split(",")
                        .map(|s| s.trim().to_string())
                        .collect();
                }
            } else {
                println!("no rule for line {}", line)
            }
        }

        // TODO: make this line by line parsing more efficient later.
        // Parse the body
        let parts: Vec<&str> = data_str.splitn(2, "\r\n\r\n").collect();
        if let Some(body_part) = parts.get(1) {
            // Just a note that "body_part" leaves trailing '\0' null bytes that need
            // to be trimmed, hence why we do trim_end_matches.
            if req.headers.content_type == "application/json"
                && let Ok(json_body) =
                    serde_json::from_str::<serde_json::Value>(body_part.trim_end_matches('\0'))
            {
                req.body = json_body;
            }
        }

        Ok(req)
    }
}

// ResponseData is the type of response and data
// given to the user.
#[derive(Debug)]
pub enum ResponseData {
    TEXT { text: Vec<u8> },
    JSON { body: Vec<u8> },
    FILE { file_name: String },
}

impl Default for ResponseData {
    fn default() -> Self {
        Self::JSON {
            body: Vec::<u8>::new(),
        }
    }
}

/* Response Writer */
#[derive(Default, Debug)]
pub struct HttpResponse {
    pub protocol: String,
    pub protocol_version: String,
    pub status_code: u16,
    pub status_text: String,
    pub response_data: ResponseData,
}

impl HttpResponse {
    pub fn response_data(&self) -> Result<String, Box<dyn std::error::Error>> {
        // Match on the reference so that we borrow, instead of move.
        match &self.response_data {
            ResponseData::FILE { file_name } => {
                let contents = fs::read_to_string(file_name.clone())?;
                let status_line = format!(
                    "{}/{} {} {}",
                    self.protocol, self.protocol_version, self.status_code, self.status_text
                );
                Ok(String::from(format!(
                    "{}\r\nContent-Length: {}\r\n\r\n{}",
                    status_line,
                    contents.len(),
                    contents
                )))
            }
            ResponseData::TEXT { text } => {
                if let Ok(contents) = String::from_utf8(text.clone()) {
                    let status_line = format!(
                        "{}/{} {} {}",
                        self.protocol, self.protocol_version, self.status_code, self.status_text
                    );
                    Ok(String::from(format!(
                        "{}\r\nContent-Length: {}\r\n\r\n{}",
                        status_line,
                        contents.len(),
                        contents
                    )))
                } else {
                    Err("unable to turn u8 vector into a string".into())
                }
            }
            ResponseData::JSON { body } => match String::from_utf8(body.clone()) {
                Ok(json_str) => match serde_json::from_str::<serde_json::Value>(&json_str) {
                    Ok(json_val) => {
                        let pretty = serde_json::to_string_pretty(&json_val)?;
                        let status_line = format!(
                            "{}/{} {} {}",
                            self.protocol,
                            self.protocol_version,
                            self.status_code,
                            self.status_text
                        );
                        Ok(format!(
                            "{}\r\nContent-Length: {}\r\n\r\n{}",
                            status_line,
                            pretty.len(),
                            pretty
                        ))
                    }
                    Err(e) => Err(format!("Invalid JSON: {}", e).into()),
                },
                Err(_) => Err("Unable to turn u8 vector into a UTF-8 string".into()),
            },
            _ => Err(format!(
                "could not send response with this type: {:?}",
                self.response_data
            )
            .into()),
        }
    }
}
