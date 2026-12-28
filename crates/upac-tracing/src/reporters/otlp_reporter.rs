use std::{borrow::Cow, collections::HashMap};

use fastrace::collector::{Reporter, SpanRecord};
use serde_json::Value;

pub struct OtlpReporter(reqwest::blocking::Client);

impl OtlpReporter {
    pub fn new(client: reqwest::blocking::Client) -> Self {
        OtlpReporter(client)
    }
}

impl Reporter for OtlpReporter {
    fn report(&mut self, spans: Vec<SpanRecord>) {
        if spans.is_empty() {
            return;
        }
        let result = self
            .0
            .post("ENDPOINT")
            .json(&to_otlp(spans))
            .send()
            .and_then(reqwest::blocking::Response::error_for_status);
        if let Err(err) = result {
            eprintln!("failed to export spans: {err}");
        }
    }
}

fn to_otlp(spans: Vec<SpanRecord>) -> Value {
    let mut services: HashMap<Cow<str>, Vec<Value>> = HashMap::new();

    for span in spans {
        let mut service = Cow::Borrowed("api");
        let mut attributes = Vec::new();
        for (key, value) in span.properties {
            if key == "service.name" {
                service = value;
            } else {
                attributes.push(attribute(&key, &value));
            }
        }

        // OTLP/JSON: IDs are hex strings and timestamps are decimal strings.
        let mut otlp = serde_json::json!({
            "traceId": format!("{:032x}", span.trace_id.0),
            "spanId": format!("{:016x}", span.span_id.0),
            "name": span.name,
            "startTimeUnixNano": span.begin_time_unix_ns.to_string(),
            "endTimeUnixNano": (span.begin_time_unix_ns + span.duration_ns).to_string(),
            "attributes": attributes,
        });
        if span.parent_id.0 != 0 {
            otlp["parentSpanId"] = format!("{:016x}", span.parent_id.0).into();
        }
        services.entry(service).or_default().push(otlp);
    }

    let resource_spans: Vec<Value> = services
        .into_iter()
        .map(|(service, spans)| {
            serde_json::json!({
                "resource": { "attributes": [attribute("service.name", &service)] },
                "scopeSpans": [{ "spans": spans }],
            })
        })
        .collect();

    serde_json::json!({ "resourceSpans": resource_spans })
}

fn attribute(key: &str, value: &str) -> Value {
    serde_json::json!({ "key": key, "value": { "stringValue": value } })
}
