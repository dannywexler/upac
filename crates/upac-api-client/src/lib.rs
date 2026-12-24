progenitor::generate_api!(spec = "openapi-spec.json");

const ENV_KEY: &str = "UPAC_API_BASE_URL";

pub fn create_client_from_env() -> Client {
    let base_url = std::env::var(ENV_KEY).unwrap_or_else(|err| {
        panic!("Tried to read {ENV_KEY} environment variable\nGot error: {err}")
    });
    Client::new(&base_url).unwrap_or_else(|err| {
        panic!("Tried to initialize Upac client from {base_url}\n Got error: {err}")
    })
}
