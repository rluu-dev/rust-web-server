# Web Server
This project is an extension of the Rust book's web server exercise which ties together all advanced Rust concepts.

I was primarily interested in building a framework around the basic web server that can:
- Handle concurrent requests
- Handle blocking tasks and async IO - and be able to differentiate
- Register handlers
- Register middlewares
- Support N types of response types and formats: especially files, plain-text, and JSON
- Logging and metrics which is handled through the Fern logger and a standard Prometheus + Grafana setup

## Key learnings
- Learned how to navigate various ways of handling concurrency, especially the Sync + Send traits
- Learned more about lifetimes (though just copied and stored values to simplify implementation)
- Navigating cargo and digging more into community packages for various purposes
- Learned more about the internals of web frameworks and how exactly things are implemented

## Key challenges
- Fighting the type system and compiler - though was a great learning experience
- Still have remaining perf plateaus when we cross a hundred concurrent connections - the p99 latencies start spiking to seconds

## How do you use this?

### Prerequisites

1. **Database Setup**: Start the PostgreSQL database using Docker Compose:
   ```bash
   cd docker
   docker-compose up -d postgres
   ```

2. **Monitoring Setup** (Optional): Start Prometheus and Grafana for metrics:
   ```bash
   cd docker
   docker-compose up -d prometheus grafana
   ```
   - Grafana will be available at http://localhost:3000 (admin/admin)
   - Prometheus will be available at http://localhost:9090

### Running the Web Server

The server can be configured using command-line arguments or environment variables:

```bash
# Basic usage with default settings
cargo run --bin main

# Production-like setup with custom configuration
RUSTFLAGS="--cfg tokio_allow_from_blocking_fd" cargo run --bin main -- \
  -p 2424 \
  --database-conn "postgres://user:password@localhost:5432/defaultdb" \
  -vv \
  --log-dest stdout

# Using environment variables
DATABASE_URL="postgres://user:password@localhost:5432/defaultdb" \
PORT=2424 \
cargo run --bin main -- -vv
```

**Configuration Options:**
- `-p, --port <PORT>`: Server port (default: 2424, env: `PORT`)
- `-d, --database-conn <URL>`: Database connection string (env: `DATABASE_URL`)
- `-v, --verbose`: Enable debug logging (`-v`) or trace logging (`-vv`)
- `--log-dest <DEST>`: Log destination - `stdout`, `stderr`, or `file`
- `--log-file <FILE>`: Log file name when using file destination (default: `app.log`)

### Load Testing

Run performance tests against your server:

```bash
# Basic load test with 10 concurrent workers for 20 seconds
cargo run --bin load_test -- \
  -u http://localhost:2424 \
  -d 20 \
  -c 10

# High-concurrency test
cargo run --bin load_test -- \
  -u http://localhost:2424 \
  -d 60 \
  -c 500 \
  -s load_test_config.json
```

**Load Test Options:**
- `-u, --url <URL>`: Target server URL (default: http://localhost:8080)
- `-c, --concurrency <NUM>`: Number of concurrent workers (default: 10)
- `-d, --duration <SECS>`: Test duration in seconds (default: 60)
- `-s, --config <FILE>`: Route configuration file (default: load_test_config.json)

### Available Endpoints

- `GET /`: Serves static HTML file
- `PUT /`: Fast JSON response (for testing)
- `POST /`: Text response with simulated processing time
- `GET /metrics`: Prometheus metrics endpoint

### Monitoring

If you started the monitoring stack:
1. Visit http://localhost:3000 for Grafana dashboards
2. Visit http://localhost:9090 for Prometheus metrics
3. Server metrics are available at http://localhost:2424/metrics

### Development Notes

- The server handles both sync and async request handlers
- Middleware stack includes logging, metrics collection, and authentication
- Database pool is configured for high concurrency (200 max connections)
- Built-in load testing tool for performance validation
