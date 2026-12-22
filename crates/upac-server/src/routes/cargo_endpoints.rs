use salvo::{Router, extract::PathParam};

pub fn cargo_endpoints() -> Router {
    Router::with_path("cargo").push(Router::with_path("{crate_name}").get(get_crate))
}

/// Search for cargo crate by name
#[salvo::prelude::endpoint]
async fn get_crate(crate_name: PathParam<String>) -> String {
    format!("Searching for cargo crate with name: {crate_name}")
}
