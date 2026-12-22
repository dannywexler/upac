use salvo::prelude::*;

use crate::routes::cargo_endpoints::cargo_endpoints;

mod cargo_endpoints;

pub fn api_endpoints() -> Router {
    Router::with_path("api").push(cargo_endpoints())
}
