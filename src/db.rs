use sqlx::AnyPool;
use sqlx::any::install_default_drivers;

// create_generic_pool creates an "AnyPool" which uses the conn string to determine what
// type of database pool to create.
pub async fn create_generic_pool(database_url: &str) -> Result<AnyPool, sqlx::Error> {
    // The first call of this will install drivers.
    // All subsequent calls should be no-op.
    // End result == drivers installed once.
    install_default_drivers();
    AnyPool::connect(database_url).await
}
