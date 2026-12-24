use salvo::{extract::PathParam, prelude::*};
use upac_db::table::{cargo_tbl::CargoCrateInfo, upkg_tbl::UpkgInfo};

pub fn cargo_endpoints() -> Router {
    Router::with_path("cargo").push(Router::with_path("{crate_name}").get(get_crate))
}

/// Search for cargo crate by name
#[salvo::prelude::endpoint(status_codes(200, 404, 500))]
async fn get_crate(
    crate_name: PathParam<String>,
) -> Result<Json<CargoCrateInfo>, StatusError> {
    Ok(Json(
        UpkgInfo::get_cargo_crate(crate_name.to_string())
            .await
            .map_err(|welds_error| {
                StatusError::internal_server_error()
                    .brief(format!("Error querying database: {welds_error}"))
                    .cause(welds_error)
            })?
            .ok_or_else(|| {
                StatusError::not_found()
                    .brief(format!("Could not find Cargo crate {crate_name}"))
            })?,
    ))
}
