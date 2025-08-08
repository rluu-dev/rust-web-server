use clap::Parser;
use colored::*;
use rand::prelude::*;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Target URL to load test
    #[arg(short, long, default_value = "http://localhost:8080")]
    url: String,

    /// Number of concurrent workers
    #[arg(short, long, default_value_t = 10)]
    concurrency: usize,

    /// Duration to run the test in seconds
    #[arg(short, long, default_value_t = 60)]
    duration: u64,

    /// Configuration file for routes and weights
    #[arg(short='s', long, default_value = "load_test_config.json")]
    config: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct LoadTestConfig {
    routes: Vec<RouteConfig>,
}

#[derive(Debug, Serialize, Deserialize)]
struct RouteConfig {
    path: String,
    method: String,
    weight: u32,
    headers: Option<HashMap<String, String>>,
    body: Option<serde_json::Value>,
}

#[derive(Debug, Clone)]
pub struct TestResult {
    pub route: String,
    pub method: String,
    pub status_code: u16,
    pub response_time: Duration,
    pub success: bool,
    pub error: Option<String>,
}

#[derive(Debug)]
struct Histogram {
    buckets: HashMap<u16, usize>,
    response_times: Vec<Duration>,
    total_requests: usize,
    successful_requests: usize,
    failed_requests: usize,
}

impl Histogram {
    fn new() -> Self {
        Self {
            buckets: HashMap::new(),
            response_times: Vec::new(),
            total_requests: 0,
            successful_requests: 0,
            failed_requests: 0,
        }
    }

    fn add_result(&mut self, result: &TestResult) {
        self.total_requests += 1;
        
        if result.success {
            self.successful_requests += 1;
        } else {
            self.failed_requests += 1;
        }

        *self.buckets.entry(result.status_code).or_insert(0) += 1;
        self.response_times.push(result.response_time);
    }

    fn print_report(&mut self) {
        println!("\n{}", "=".repeat(80));
        println!("{}", "LOAD TEST RESULTS".bold().blue());
        println!("{}", "=".repeat(80));
        
        // Summary
        println!("\n{}", "SUMMARY".bold().green());
        println!("Total Requests: {}", self.total_requests.to_string().yellow());
        println!("Successful: {}", self.successful_requests.to_string().green());
        println!("Failed: {}", self.failed_requests.to_string().red());
        
        let success_rate = if self.total_requests > 0 {
            (self.successful_requests as f64 / self.total_requests as f64) * 100.0
        } else {
            0.0
        };
        println!("Success Rate: {:.2}%", success_rate);

        // Response time statistics
        if !self.response_times.is_empty() {
            self.response_times.sort();
            let min = self.response_times.first().unwrap();
            let max = self.response_times.last().unwrap();
            let avg = self.response_times.iter().sum::<Duration>() / self.response_times.len() as u32;
            let median = self.response_times[self.response_times.len() / 2];
            let p95 = self.response_times[(self.response_times.len() as f64 * 0.95) as usize];
            let p99 = self.response_times[(self.response_times.len() as f64 * 0.99) as usize];

            println!("\n{}", "RESPONSE TIME STATISTICS".bold().green());
            println!("Min: {:?}", min);
            println!("Max: {:?}", max);
            println!("Average: {:?}", avg);
            println!("Median: {:?}", median);
            println!("95th Percentile: {:?}", p95);
            println!("99th Percentile: {:?}", p99);
        }

        // Status code distribution
        println!("\n{}", "STATUS CODE DISTRIBUTION".bold().green());
        let mut sorted_buckets: Vec<_> = self.buckets.iter().collect();
        sorted_buckets.sort_by_key(|(code, _)| **code);
        
        for (status_code, count) in sorted_buckets {
            let percentage = (*count as f64 / self.total_requests as f64) * 100.0;
            let color = match status_code {
                200..=299 => "green",
                300..=399 => "blue",
                400..=499 => "yellow",
                _ => "red",
            };
            
            let bar_length = ((percentage / 100.0) * 50.0) as usize;
            let bar = "█".repeat(bar_length);
            
            println!(
                "{:>3} | {:>6} ({:>5.1}%) | {}",
                status_code.to_string().color(color),
                count,
                percentage,
                bar.color(color)
            );
        }

        // Response time histogram
        if !self.response_times.is_empty() {
            println!("\n{}", "RESPONSE TIME HISTOGRAM".bold().green());
            self.print_response_time_histogram();
        }
    }

    fn print_response_time_histogram(&self) {        
        // Create buckets: 0-10ms, 10-50ms, 50-100ms, 100-500ms, 500ms-1s, 1s+
        let buckets = vec![
            (0, 10, "0-10ms"),
            (10, 50, "10-50ms"),
            (50, 100, "50-100ms"),
            (100, 500, "100-500ms"),
            (500, 1000, "500ms-1s"),
            (1000, u64::MAX, "1s+"),
        ];

        for (min, max, label) in buckets {
            let count = self.response_times
                .iter()
                .filter(|&&time| {
                    let ms = time.as_millis() as u64;
                    ms >= min && ms < max
                })
                .count();

            if count > 0 {
                let percentage = (count as f64 / self.response_times.len() as f64) * 100.0;
                let bar_length = ((percentage / 100.0) * 50.0) as usize;
                let bar = "█".repeat(bar_length);
                
                println!(
                    "{:>10} | {:>6} ({:>5.1}%) | {}",
                    label,
                    count,
                    percentage,
                    bar.blue()
                );
            }
        }
    }
}

struct LoadTester {
    client: Client,
    config: LoadTestConfig,
    base_url: String,
    histogram: Arc<Mutex<Histogram>>,
}

impl LoadTester {
    fn new(base_url: String, config: LoadTestConfig) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(30))
            .pool_max_idle_per_host(200)  // Increase connection pool
            .pool_idle_timeout(Duration::from_secs(90))
            .http2_keep_alive_interval(Duration::from_secs(10))
            .http2_keep_alive_timeout(Duration::from_secs(30))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            client,
            config,
            base_url,
            histogram: Arc::new(Mutex::new(Histogram::new())),
        }
    }

    fn select_route(&self) -> &RouteConfig {
        let total_weight: u32 = self.config.routes.iter().map(|r| r.weight).sum();
        let mut rng = thread_rng();
        let random_weight = rng.gen_range(0..total_weight);
        
        let mut current_weight = 0;
        for route in &self.config.routes {
            current_weight += route.weight;
            if random_weight < current_weight {
                return route;
            }
        }
        
        // Fallback to first route
        &self.config.routes[0]
    }

    async fn make_request(&self, route: &RouteConfig) -> TestResult {
        let start_time = Instant::now();
        let url = format!("{}{}", self.base_url, route.path);
        
        let mut request_builder = match route.method.to_uppercase().as_str() {
            "GET" => self.client.get(&url),
            "POST" => self.client.post(&url),
            "PUT" => self.client.put(&url),
            "DELETE" => self.client.delete(&url),
            "PATCH" => self.client.patch(&url),
            _ => self.client.get(&url),
        };

        // Add headers
        if let Some(headers) = &route.headers {
            for (key, value) in headers {
                request_builder = request_builder.header(key, value);
            }
        }

        // Add body for POST/PUT/PATCH
        if let Some(body) = &route.body {
            if matches!(route.method.to_uppercase().as_str(), "POST" | "PUT" | "PATCH") {
                // Convert serde_json::Value to a string and send as body
                if let Ok(json_string) = serde_json::to_string(body) {
                    // Remove this line - Content-Type is already in the config
                    // request_builder = request_builder.header("Content-Type", "application/json");
                    request_builder = request_builder.body(json_string);
                }
            }
        }

        let response = request_builder.send().await;
        let response_time = start_time.elapsed();

        match response {
            Ok(resp) => {
                let status_code = resp.status().as_u16();
                TestResult {
                    route: route.path.clone(),
                    method: route.method.clone(),
                    status_code,
                    response_time,
                    success: status_code < 400,
                    error: None,
                }
            }
            Err(e) => TestResult {
                route: route.path.clone(),
                method: route.method.clone(),
                status_code: 0,
                response_time,
                success: false,
                error: Some(e.to_string()),
            },
        }
    }

    async fn worker(&self, worker_id: usize) {
        println!("Worker {} started", worker_id);
        
        loop {
            let route = self.select_route();
            let result = self.make_request(route).await;
            
            {
                let mut histogram = self.histogram.lock().await;
                histogram.add_result(&result);
            }

            // Small delay to prevent overwhelming
            // We see that we keep the server healthy enough when we have a delay
            // of around 100ms. This means we should shoot to give some backoff
            // between requests so we can let downstream drain them fast enough.
            // Monitoring like this:
            // while true; do
            //    echo "$(date): $(lsof -i :2424 | wc -l) connections"
            //    sleep 1
            // done
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    async fn run(&self, concurrency: usize, duration: Duration) {
        println!("Starting load test with {} workers for {:?}", concurrency, duration);
        println!("Target: {}", self.base_url);
        println!("Routes: {}", self.config.routes.len());
        
        let mut handles = Vec::new();
        
        // Start workers
        for i in 0..concurrency {
            let tester = self.clone();
            let handle = tokio::spawn(async move {
                tester.worker(i).await;
            });
            handles.push(handle);
        }

        // Wait for duration
        tokio::time::sleep(duration).await;
        
        // Cancel all workers
        for handle in handles {
            handle.abort();
        }

        // Print final report
        let mut histogram = self.histogram.lock().await;
        histogram.print_report();
    }
}

impl Clone for LoadTester {
    fn clone(&self) -> Self {
        Self {
            client: self.client.clone(),
            config: self.config.clone(),
            base_url: self.base_url.clone(),
            histogram: self.histogram.clone(),
        }
    }
}

impl Clone for LoadTestConfig {
    fn clone(&self) -> Self {
        Self {
            routes: self.routes.clone(),
        }
    }
}

impl Clone for RouteConfig {
    fn clone(&self) -> Self {
        Self {
            path: self.path.clone(),
            method: self.method.clone(),
            weight: self.weight,
            headers: self.headers.clone(),
            body: self.body.clone(),
        }
    }
}

fn create_default_config() -> LoadTestConfig {
    LoadTestConfig {
        routes: vec![
            RouteConfig {
                path: "/".to_string(),
                method: "GET".to_string(),
                weight: 50,
                headers: None,
                body: None,
            },
            RouteConfig {
                path: "/api/users".to_string(),
                method: "GET".to_string(),
                weight: 30,
                headers: None,
                body: None,
            },
            RouteConfig {
                path: "/api/users".to_string(),
                method: "POST".to_string(),
                weight: 20,
                headers: Some(HashMap::from([
                    ("Content-Type".to_string(), "application/json".to_string()),
                ])),
                body: Some(serde_json::json!({
                    "name": "Test User",
                    "email": "test@example.com"
                })),
            },
        ],
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Args::parse();

    // Load or create configuration
    let config = if std::path::Path::new(&args.config).exists() {
        let config_str = std::fs::read_to_string(&args.config)?;
        serde_json::from_str(&config_str)?
    } else {
        println!("Config file not found, creating default configuration...");
        let config = create_default_config();
        let config_str = serde_json::to_string_pretty(&config)?;
        std::fs::write(&args.config, config_str)?;
        println!("Default configuration saved to {}", args.config);
        config
    };

    let tester = LoadTester::new(args.url, config);
    tester.run(args.concurrency, Duration::from_secs(args.duration)).await;

    Ok(())
} 