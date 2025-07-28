use sqlx::{PgPool, postgres::PgPoolOptions};
use std::time::Duration;

/// Create and return a configured PostgreSQL connection pool.
pub async fn create_pg_pool(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(5)
        .acquire_timeout(Duration::from_secs(5))
        .connect(database_url)
        .await
}
