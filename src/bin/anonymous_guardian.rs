#[tokio::main]
async fn main() -> Result<(), mercury_land::error::ServerError> {
    mercury_land::guardian::run().await
}
