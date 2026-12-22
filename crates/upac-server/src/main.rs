mod routes;
mod server;
use server::*;

#[tokio::main]
async fn main() {
    start_server().await
}
