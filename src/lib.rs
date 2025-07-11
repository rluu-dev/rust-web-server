use std::{sync::{mpsc, Arc, Mutex}, thread};

/**
 * Async workers
 */
pub struct Worker {
    id: usize,
    thread: Option<thread::JoinHandle<()>>
}

impl Worker {
    fn new(id: usize, receiver: Arc<Mutex<mpsc::Receiver<Message>>>) -> Worker {
        let thread = thread::spawn(move || loop{
            let message = receiver.lock().unwrap().recv().unwrap();
            match message {
                Message::NewJob(job) => {
                    println!("Worker {} got a job and is executing...", id);
                    job();
                },
                Message::Terminate => {
                    println!("Worker {} is now terminating.", id);
                    break;
                }
            }
        });
        Worker { id: id, thread: Some(thread) }
    }
}

type Job = Box<dyn FnOnce() + Send + 'static>;

enum Message {
    NewJob(Job),
    Terminate,
}

pub struct ThreadPool {
    workers: Vec<Worker>,
    sender: mpsc::Sender<Message>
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
        ThreadPool {workers, sender: tx}
    }

    pub fn execute<F>(&self, f: F) 
    where F: FnOnce() + Send + 'static 
    {
        let job = Box::new(f);
        self.sender.send(Message::NewJob(job)).unwrap();
    }
}

/* Input parser */
#[derive(Clone, Copy)]
pub struct HttpParser ();

impl HttpParser {
    pub fn new() -> Self {
        HttpParser()
    }

    pub fn read(&self, buf: [u8; 1024]) -> () {
        let utf8_data = String::from_utf8_lossy(&buf);
        println!("{}", utf8_data)
    }
}