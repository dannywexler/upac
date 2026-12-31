use std::fmt::Display;

use fastrace::collector::Config;
use fastrace::{collector::SpanContext, local::LocalParentGuard};
use reqwest::blocking::Client;
use upac_env::{COLLECT_ENV, SERVER_ENV};

use crate::reporters::seq_reporter::SeqSpanReporter;

pub const SERVICE_NAME_KEY: &str = "service.name";
pub const SKIP_THIS_SPAN: &str = "SKIP_THIS_SPAN";
pub const EXCEPTION_KEY: &str = "exception";

#[derive(strum_macros::Display)]
pub enum FetchCacheStatus {
    Hit,
    Miss,
    Modified,
    NotModified,
}

#[derive(strum_macros::Display)]
pub enum AppService {
    Api,
    Collect,
    Compress,
    Db,
    Download,
    Extract,
    Fetch,
    FetchManager,
    Git,
}

pub struct AppSpan {
    inner: fastrace::Span,
    app_service: String,
}

impl AppSpan {
    pub fn add_attr(&self, key: impl AsRef<str>, value: impl Into<serde_json::Value>) {
        let key = key
            .as_ref()
            .trim_start_matches(self.app_service.as_str())
            .trim_start_matches('.');
        let key = format!("{}.{}", self.app_service, key);
        let mut value = value.into().to_string();
        if value.starts_with('"') {
            value.remove(0);
        }
        if value.ends_with('"') {
            value.pop();
        }
        self.inner.add_property(|| (key, value));
    }

    pub fn db_primary_key(&self, column_name: String, value: impl Display) {
        self.add_attr("primary_key.column", column_name);
        self.add_attr("primary_key.value", value.to_string());
    }

    pub fn record_exception(&self, exception_details: String) {
        self.inner
            .add_property(|| (EXCEPTION_KEY, exception_details));
    }
}

impl AppSpan {
    pub fn new(ft_span: fastrace::Span, app_service: AppService) -> Self {
        let app_service = app_service.to_string();
        ft_span.add_property(|| (SERVICE_NAME_KEY, app_service.clone()));
        AppSpan {
            inner: ft_span,
            app_service,
        }
    }
}

pub fn start_root_span(
    app_service: AppService,
    span_name: impl AsRef<str>,
) -> (AppSpan, LocalParentGuard) {
    let root_span =
        fastrace::Span::root(span_name.as_ref().to_string(), SpanContext::random());
    let local_parent = root_span.set_local_parent();
    let app_span = AppSpan::new(root_span, app_service);
    (app_span, local_parent)
}

pub fn start_child_span(app_service: AppService, span_name: impl AsRef<str>) -> AppSpan {
    let ft_span = fastrace::Span::enter_with_local_parent(span_name.as_ref().to_string());
    AppSpan::new(ft_span, app_service)
}

pub fn init_collector_tracing() {
    let endpoint = COLLECT_ENV.LOGS_ENDPOINT.clone();
    let client = std::thread::spawn(Client::new)
        .join()
        .expect("Must be able to build reqwest HTTP client");
    fastrace::set_reporter(SeqSpanReporter::new(client, endpoint), Config::default());
}

pub fn init_server_tracing() {
    let endpoint = SERVER_ENV.LOGS_ENDPOINT.clone();
    let client = std::thread::spawn(Client::new)
        .join()
        .expect("Must be able to build reqwest HTTP client");
    fastrace::set_reporter(SeqSpanReporter::new(client, endpoint), Config::default());
}
