use clap::Parser;

// AppConfig houses the configuration parameters for our application.
// It's an entry point for all the flags and env var overrides we
// allow in our app.
#[derive(Parser, Debug)]
#[command(
    version = "0.0.1",
    about = "This is a minimal web server framework",
    long_about = "This is a web server framework whose aim it is to learn about how to build a web server from scratch and learn about the internals and optimization parameters"
)]
pub struct AppConfig {
    #[arg(
        help = "the database connection URL the application should connect to",
        short = 'd',
        long = "database-conn",
        env = "DATABASE_URL",
        default_value = "postgres://postgres:postgres@localhost:5432/defaultdb"
    )]
    pub database_url: String,
    #[arg(
        help = "the port for the HTTP server to listen on",
        short = 'p',
        long = "port",
        env = "PORT",
        default_value = "2424"
    )]
    pub port: u32,
}
