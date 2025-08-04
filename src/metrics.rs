use lazy_static::lazy_static;
use prometheus::{Counter, Histogram, IntGauge, Registry, TextEncoder, Encoder};

// This initializes all of these metrics at runtime instead of compile time.
// Still refers to static places in memory.
lazy_static! {
    pub static ref REGISTRY: Registry = Registry::new();
    
    pub static ref HTTP_REQUESTS_TOTAL: Counter = Counter::new(
        "http_requests_total",
        "Total number of HTTP requests"
    ).expect("metric can be created");
    
    pub static ref HTTP_REQUEST_DURATION_SECONDS: Histogram = Histogram::with_opts(
        prometheus::HistogramOpts::new(
            "http_request_duration_seconds",
            "HTTP request duration in seconds"
        ).buckets(vec![0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0])
    ).expect("metric can be created");
    
    pub static ref HTTP_REQUESTS_IN_FLIGHT: IntGauge = IntGauge::new(
        "http_requests_in_flight",
        "Number of HTTP requests currently being processed"
    ).expect("metric can be created");
    
    pub static ref HTTP_RESPONSES_BY_STATUS: Counter = Counter::new(
        "http_responses_total",
        "Total HTTP responses by status code"
    ).expect("metric can be created");
}

// Initializes our metrics so that they can be surfaced through
// the /metrics endpoint, which is sent as text/plain data,
// for our metrics_handler.
pub fn init_metrics() {
    REGISTRY.register(Box::new(HTTP_REQUESTS_TOTAL.clone()))
        .expect("collector can be registered");
    
    REGISTRY.register(Box::new(HTTP_REQUEST_DURATION_SECONDS.clone()))
        .expect("collector can be registered");
    
    REGISTRY.register(Box::new(HTTP_REQUESTS_IN_FLIGHT.clone()))
        .expect("collector can be registered");
    
    REGISTRY.register(Box::new(HTTP_RESPONSES_BY_STATUS.clone()))
        .expect("collector can be registered");
}

// gather_metrics pulls the metrics stored in the registry and surfaces it into a string
// result which is then served as a UTF8 TEXT to the client when they make a request.
// This makes it scrapeable.
pub fn gather_metrics() -> Result<String, Box<dyn std::error::Error + Send + Sync + 'static>> {
    let encoder = TextEncoder::new();
    let metric_families = REGISTRY.gather();
    let mut buffer = Vec::new();
    encoder.encode(&metric_families, &mut buffer)?;
    Ok(String::from_utf8(buffer)?)
}