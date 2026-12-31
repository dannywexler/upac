use std::{sync::LazyLock, time::Duration};

use fluent_io::{
    fetch::{
        FetchError, FetchErrorCause, FluentFetch,
        headers::{RequestHeaders, ResponseHeaders},
    },
    file::{FileActions, FluentFile},
    folder::{Folder, FolderActions},
    url::Hurl,
};
use jiff::Timestamp;
use reqwest::{Method, StatusCode};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use upac_tracing::{AppService, FetchCacheStatus, start_child_span};

const MIN_API_DELAY_MS: u64 = 120;
const MAX_API_DELAY_MS: u64 = 750;

pub const GITHUB_API: &str = "https://api.github.com";

static GITHUB_TOKEN: LazyLock<String> =
    LazyLock::new(|| std::env::var("GITHUB_TOKEN").expect("Must have GITHUB_TOKEN"));

static GITHUB_API_HEADERS: LazyLock<[(String, String); 4]> = LazyLock::new(|| {
    let bearer_auth = format!("Bearer {}", *GITHUB_TOKEN);
    [
        ("Accept".into(), "application/vnd.github+json".into()),
        ("Authorization".into(), bearer_auth),
        ("User-Agent".into(), "upac".into()),
        ("X-GitHub-Api-Version".into(), "2026-03-10".into()),
    ]
});

static FETCH_DATA_FOLDER: LazyLock<Folder> = LazyLock::new(|| {
    Folder::new(std::env::var("DATA_FOLDER").unwrap_or("data".into())).folder("fetch")
});

pub struct FetchItOptions {
    fresh_for: Duration,
    include_response_headers: bool,
}

impl FetchItOptions {
    pub fn new(fresh_for: Duration) -> Self {
        Self {
            fresh_for,
            include_response_headers: false,
        }
    }

    pub fn include_response_headers(self) -> Self {
        Self {
            fresh_for: self.fresh_for,
            include_response_headers: true,
        }
    }
}

#[derive(Debug, Deserialize)]
enum AnyFetchResponse {
    OK {
        body: serde_json::Value,
        request_url: String,
        request_headers: RequestHeaders,
        response_headers: ResponseHeaders,
    },
    NotModified {
        response_url: String,
    },
    NotFound {
        request_url: String,
        request_headers: RequestHeaders,
    },
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct CachedResponse {
    metadata: CachedItemMetadata,
    response_headers: ResponseHeaders,
    body: Value,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct CachedItemMetadata {
    url: String,
    expiration_date: Timestamp,
    etag: Option<String>,
}

pub async fn fetch_it<T: Serialize + DeserializeOwned + Clone>(
    hurl: &Hurl,
) -> Result<T, FetchError> {
    fetch_it_with_options(hurl, FetchItOptions::new(Duration::from_hours(24))).await
}

pub async fn fetch_it_with_options<T: Serialize + DeserializeOwned + Clone>(
    hurl: &Hurl,
    options: FetchItOptions,
) -> Result<T, FetchError> {
    let simple_url = hurl.to_string();
    let url_is_github_api = simple_url.starts_with(GITHUB_API);
    let simple_url = simple_url.trim_start_matches("https://");
    let cache_file = cache_file_for_hurl(hurl);
    let mut ff = FluentFetch::base_url(hurl.clone());

    if url_is_github_api {
        for (hdr_key, hdr_val) in GITHUB_API_HEADERS.iter() {
            ff.set_custom_header(hdr_key, hdr_val);
        }
    }
    let maybe_cached_data =
        cache_file
            .read_to_struct::<CachedResponse>()
            .ok()
            .and_then(|cached_response| {
                let val_to_check = if options.include_response_headers {
                    serde_json::json!({
                        "response_headers": cached_response.response_headers,
                        "body": cached_response.body,
                    })
                } else {
                    cached_response.body
                };
                if let Ok(valid_body) = serde_json::from_value::<T>(val_to_check) {
                    Some((valid_body, cached_response.metadata))
                } else {
                    cache_file
                        .clone()
                        .remove()
                        .expect("Must be able to remove file");
                    None
                }
            });

    if let Some((valid_body, metadata)) = maybe_cached_data.clone() {
        if metadata.expiration_date > Timestamp::now() {
            // span.fetch_outcome(simple_url, FetchCacheStatus::Hit);
            return Ok(valid_body);
        }
        if let Some(existing_etag) = metadata.etag {
            ff.set_custom_header("if-none-match", existing_etag);
        }
    }
    let span = start_child_span(
        AppService::Fetch,
        "{host}{path}?{query} -> {cache_status}. Inflight {inflight}ms. Slept {slept}ms",
    );
    span.add_attr("host", hurl.host().to_string());
    span.add_attr("path", hurl.path_str());
    span.add_attr("query", hurl.query());

    let mut sleep_duration = Duration::ZERO;
    let request_start_time = tokio::time::Instant::now();
    let valid_response = ff.get::<AnyFetchResponse>().await?;
    let request_millis = request_start_time.elapsed().as_millis() as u64;
    match valid_response {
        AnyFetchResponse::OK {
            body,
            request_url,
            request_headers,
            response_headers,
        } => {
            let response_body = if options.include_response_headers {
                serde_json::json!({
                    "body": body.clone(),
                    "response_headers": response_headers,
                })
            } else {
                body.clone()
            };
            let valid_body = serde_json::from_value::<T>(response_body).map_err(
                |serde_json_error| FetchError {
                    request_url,
                    request_headers,
                    method: Method::GET,
                    cause: FetchErrorCause::ParseResponse { serde_json_error },
                },
            )?;
            let cached_response = CachedResponse {
                metadata: CachedItemMetadata {
                    url: simple_url.to_string(),
                    expiration_date: Timestamp::now() + options.fresh_for,
                    etag: response_headers.custom_header("etag"),
                },
                response_headers,
                body: body.clone(),
            };
            let stringified_response = serde_json::to_string_pretty(&cached_response)
                .expect("Must be able to serialize cached_response");
            cache_file
                .write_data(stringified_response)
                .expect("Must be able to write cached_response");
            let cache_status = if maybe_cached_data.is_some() {
                FetchCacheStatus::Modified
            } else {
                FetchCacheStatus::Miss
            };
            if url_is_github_api && request_millis < MAX_API_DELAY_MS {
                sleep_duration = Duration::from_millis(MAX_API_DELAY_MS - request_millis);
                tokio::time::sleep(sleep_duration).await;
            }
            span.add_attr("cache_status", cache_status.to_string());
            span.add_attr("inflight", request_millis);
            span.add_attr("slept", sleep_duration.as_millis().to_string());
            Ok(valid_body)
        }
        AnyFetchResponse::NotModified { response_url } => {
            let existing_valid_body = maybe_cached_data.unwrap_or_else(|| panic!("Can only have gotten a NotModified response for {response_url} if provided an etag from a previously existing item"));
            if url_is_github_api && request_millis < MIN_API_DELAY_MS {
                sleep_duration = Duration::from_millis(MIN_API_DELAY_MS - request_millis);
                tokio::time::sleep(sleep_duration).await;
            }
            span.add_attr("cache_status", FetchCacheStatus::NotModified.to_string());
            span.add_attr("inflight", request_millis);
            span.add_attr("slept", sleep_duration.as_millis().to_string());
            Ok(existing_valid_body.0)
        }
        AnyFetchResponse::NotFound {
            request_url,
            request_headers,
        } => Err(FetchError {
            request_url,
            request_headers,
            method: Method::GET,
            cause: FetchErrorCause::UnhandledStatus {
                status_code: StatusCode::NOT_FOUND,
                status_text: "NotFound".into(),
            },
        }),
    }
}

fn cache_file_for_hurl(hurl: &Hurl) -> FluentFile {
    let url_hash = blake3::hash(hurl.to_string().as_bytes()).to_string();
    let first_2_letters = url_hash[0..2].to_string();
    let rest_letters = url_hash[2..].to_string();
    FluentFile::new_with_ext(
        FETCH_DATA_FOLDER.folder(first_2_letters),
        rest_letters,
        "json",
    )
}

#[cfg(test)]
mod test {
    use std::time::Duration;

    use fluent_io::url::Hurl;

    use crate::fetching::{FetchItOptions, fetch_it_with_options};

    const BASE_URL: &str = "https://dummyjson.com/users/1";
    const DUR: Duration = Duration::from_secs(20);

    #[tokio::test]
    async fn test_caching_fetch() {
        let hurl = Hurl::parse_string(BASE_URL).expect("valid url");

        fetch_it_with_options::<serde_json::Value>(&hurl, FetchItOptions::new(DUR))
            .await
            .expect("Can fetch");
    }
}
