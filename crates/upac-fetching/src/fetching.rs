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
use reqwest::Method;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use upac_tracing::{AppService, FetchCacheStatus, start_child_span};

static FETCH_DATA_FOLDER: LazyLock<Folder> = LazyLock::new(|| {
    Folder::new(std::env::var("DATA_FOLDER").unwrap_or("data".into())).folder("fetch")
});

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
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct CachedResponse {
    metadata: CachedItemMetadata,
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
    fresh_for: Duration,
) -> Result<T, FetchError> {
    let simple_url = hurl.to_string();
    let simple_url = simple_url.trim_start_matches("https://");
    let span = start_child_span(AppService::Fetch, simple_url);
    let cache_file = cache_file_for_hurl(&hurl);
    let mut ff = FluentFetch::base_url(hurl.clone());

    let maybe_cached_data =
        cache_file
            .read_to_struct::<CachedResponse>()
            .ok()
            .and_then(|cached_response| {
                if let Ok(valid_body) = serde_json::from_value::<T>(cached_response.body)
                {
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
            span.fetch_outcome(simple_url, FetchCacheStatus::Hit);
            return Ok(valid_body);
        }
        if let Some(existing_etag) = metadata.etag {
            ff.set_custom_header("if-none-match", existing_etag);
        }
    }

    let valid_response = ff.get::<AnyFetchResponse>().await?;
    match valid_response {
        AnyFetchResponse::OK {
            body,
            request_url,
            request_headers,
            response_headers,
        } => {
            let valid_body = serde_json::from_value::<T>(body.clone()).map_err(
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
                    expiration_date: Timestamp::now() + fresh_for,
                    etag: response_headers.custom_header("etag"),
                },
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
            span.fetch_outcome(simple_url, cache_status);
            Ok(valid_body)
        }
        AnyFetchResponse::NotModified { response_url } => {
            let existing_valid_body = maybe_cached_data.unwrap_or_else(|| panic!("Can only have gotten a NotModified response for {response_url} if provided an etag from a previously existing item"));

            span.fetch_outcome(simple_url, FetchCacheStatus::NotModified);
            Ok(existing_valid_body.0)
        }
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

    use crate::fetching::fetch_it;

    const BASE_URL: &str = "https://dummyjson.com/users/1";
    const DUR: Duration = Duration::from_secs(20);

    #[tokio::test]
    async fn test_caching_fetch() {
        let hurl = Hurl::parse_string(BASE_URL).expect("valid url");

        fetch_it::<serde_json::Value>(&hurl, DUR)
            .await
            .expect("Can fetch");
    }
}
