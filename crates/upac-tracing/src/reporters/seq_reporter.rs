use fastrace::collector::{Reporter, SpanRecord};
use jiff::Timestamp;
use reqwest::{
    blocking::{Client, Response},
    header::CONTENT_TYPE,
};

use crate::{EXCEPTION_KEY, SERVICE_NAME_KEY, SKIP_THIS_SPAN};

const PERIOD_SPACE: &str = ". ";
const PERIOD_SPACE_PLACEHOLDER: &str = "_PERIOD_SPACE_";

pub struct SeqSpanReporter {
    client: Client,
    endpoint: String,
}

impl SeqSpanReporter {
    pub fn new(client: Client, endpoint: String) -> Self {
        SeqSpanReporter { client, endpoint }
    }
}

impl Reporter for SeqSpanReporter {
    fn report(&mut self, spans: Vec<SpanRecord>) {
        if spans.is_empty() {
            return;
        }
        let body = spans
            .into_iter()
            .filter(|sp| sp.name != SKIP_THIS_SPAN)
            .map(to_seq_span)
            .collect::<Vec<_>>()
            .join("\n");

        let res = self
            .client
            .post(self.endpoint.clone())
            .header(CONTENT_TYPE, "application/vnd.serilog.clef")
            .body(body)
            .send()
            .and_then(Response::error_for_status)
            .and_then(Response::text);

        if let Err(err) = res {
            eprintln!("ERROR from Seq: {err}\n{err:#?}");
        }
    }
}

fn to_seq_span(sp: SpanRecord) -> String {
    let mut val = serde_json::json!({
        "@t": nano_to_ts(sp.begin_time_unix_ns + sp.duration_ns),
        "@tr": format!("{:032x}", sp.trace_id.0),
        "@sp": format!("{:016x}", sp.span_id.0),
        "@st": nano_to_ts(sp.begin_time_unix_ns),
    });

    if sp.parent_id.0 != 0 {
        val["@ps"] = format!("{:016x}", sp.parent_id.0).into()
    }

    for (p_key, p_val) in sp.properties {
        if p_key == SERVICE_NAME_KEY {
            let service_name = p_val.to_string();

            let span_name = sp
                .name
                .replace("{", format!("{{{service_name}_").as_str())
                .replace(PERIOD_SPACE, PERIOD_SPACE_PLACEHOLDER)
                .replace(".", "_")
                .replace(PERIOD_SPACE_PLACEHOLDER, PERIOD_SPACE);

            val["Application"] = service_name.into();
            val["@mt"] = span_name.into();
        } else if p_key == EXCEPTION_KEY {
            println!("seq_reporter -> found exception: {p_val}");
            val["@x"] = p_val.into();
            val["@l"] = "ERROR".into();
        } else {
            let p_key = p_key.to_string().replace(".", "_");
            if let Ok(num_val) = p_val.parse::<u64>() {
                val[p_key] = num_val.into()
            } else {
                val[p_key] = p_val.into()
            }
        }
    }

    val.to_string()
}

fn nano_to_ts(ns: u64) -> String {
    Timestamp::from_nanosecond(ns as i128)
        .expect("Must be valid timestamp")
        .to_string()
}
