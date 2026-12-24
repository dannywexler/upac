use salvo::{
    extract::{PathParam, QueryParam},
    prelude::*,
};
use upac_db::{
    db_queries::UpkgQueryParams,
    table::{cargo_tbl::CargoCrateInfo, upkg_tbl::UpkgInfo},
};

pub fn cargo_endpoints() -> Router {
    Router::with_path("cargo")
        .get(find_crates)
        .push(Router::with_path("{crate_name}").get(get_crate))
}

/// Find a Cargo crate by name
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

/// Search for Cargo crates with various query params
#[salvo::prelude::endpoint(status_codes(200, 500))]
async fn find_crates(
    search_term: QueryParam<String, false>,
    days_ago_updated: QueryParam<u16, false>,
    min_recent_downloads: QueryParam<u32, false>,
) -> Result<Json<Vec<UpkgInfo>>, StatusError> {
    Ok(Json(
        UpkgInfo::find_any(UpkgQueryParams {
            search_term: search_term.into_inner(),
            days_ago_updated: days_ago_updated.into_inner(),
            min_recent_downloads: min_recent_downloads.into_inner(),
            ..Default::default()
        })
        .await
        .map_err(|welds_error| {
            StatusError::internal_server_error()
                .brief(format!("Error querying database: {welds_error}"))
                .cause(welds_error)
        })?,
    ))
}
