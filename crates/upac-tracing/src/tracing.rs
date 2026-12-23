use std::fmt::Display;

use fastrace::{collector::SpanContext, local::LocalParentGuard};

use crate::SERVICE_NAME_KEY;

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

impl Display for AppService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppService::Api => f.write_str("Api"),
            AppService::Collect => f.write_str("Collect"),
            AppService::Compress => f.write_str("Compress"),
            AppService::Db => f.write_str("Db"),
            AppService::Download => f.write_str("Download"),
            AppService::Extract => f.write_str("Extract"),
            AppService::Fetch => f.write_str("Fetch"),
            AppService::Git => f.write_str("Git"),
        }
    }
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
        let prefix = "collect.";
        let key = key.as_ref().trim_start_matches(prefix);
        self.add_attr(format!("{}{}", prefix, key), value);
    }

    pub fn db_attr(&self, key: impl AsRef<str>, value: impl Into<serde_json::Value>) {
        let prefix = "db.";
        let key = key.as_ref().trim_start_matches(prefix);
        self.add_attr(format!("{}{}", prefix, key), value);
    }

    pub fn db_primary_key(&self, column_name: String, value: impl Display) {
        self.db_attr("primary_key.column", column_name);
        self.db_attr("primary_key.value", value.to_string());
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
