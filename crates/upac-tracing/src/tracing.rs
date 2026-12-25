use std::fmt::Display;

use fastrace::{collector::SpanContext, local::LocalParentGuard};

use crate::SERVICE_NAME_KEY;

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
    Git,
}

pub struct AppSpan {
    inner: fastrace::Span,
}

impl AppSpan {
    pub fn add_attr(&self, key: impl AsRef<str>, value: impl Into<serde_json::Value>) {
        self.inner
            .add_property(|| (key.as_ref().to_string(), value.into().to_string()));
    }

    pub fn collect_attr(
        &self,
        key: impl AsRef<str>,
        value: impl Into<serde_json::Value>,
    ) {
        self.prefixed_attr("collect", key, value);
    }

    pub fn db_attr(&self, key: impl AsRef<str>, value: impl Into<serde_json::Value>) {
        self.prefixed_attr("db", key, value);
    }

    pub fn db_primary_key(&self, column_name: String, value: impl Display) {
        self.db_attr("primary_key.column", column_name);
        self.db_attr("primary_key.value", value.to_string());
    }

    pub fn fetch_outcome(&self, url: impl AsRef<str>, status: FetchCacheStatus) {
        let prefix = "fetch";
        self.prefixed_attr(prefix, "url", url.as_ref());
        self.prefixed_attr(prefix, "cache_status", status.to_string());
    }

    fn prefixed_attr(
        &self,
        prefix: impl AsRef<str>,
        key: impl AsRef<str>,
        value: impl Into<serde_json::Value>,
    ) {
        let prefix = format!("{}.", prefix.as_ref().trim_end_matches('.'));
        let prefix = prefix.as_str();

        let key = key.as_ref().trim_start_matches(prefix);
        self.add_attr(format!("{}{}", prefix, key), value);
    }
}

impl From<fastrace::Span> for AppSpan {
    fn from(value: fastrace::Span) -> Self {
        AppSpan { inner: value }
    }
}

pub fn start_root_span(
    app_service: AppService,
    span_name: impl AsRef<str>,
) -> (AppSpan, LocalParentGuard) {
    let root_span =
        fastrace::Span::root(span_name.as_ref().to_string(), SpanContext::random())
            .with_property(|| (SERVICE_NAME_KEY, app_service.to_string()));
    let local_parent = root_span.set_local_parent();
    (root_span.into(), local_parent)
}

pub fn start_child_span(app_service: AppService, span_name: impl AsRef<str>) -> AppSpan {
    fastrace::Span::enter_with_local_parent(span_name.as_ref().to_string())
        .with_property(|| (SERVICE_NAME_KEY, app_service.to_string()))
        .into()
}
