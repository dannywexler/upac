use fastrace::collector::{Reporter, SpanRecord};

use crate::{AppService, SERVICE_NAME_KEY, SKIP_THIS_SPAN};

pub struct SimpleConsoleSpanReporter {
    in_collection_mode: bool,
}

impl SimpleConsoleSpanReporter {
    pub fn for_collector() -> Self {
        SimpleConsoleSpanReporter {
            in_collection_mode: true,
        }
    }

    pub fn for_server() -> Self {
        SimpleConsoleSpanReporter {
            in_collection_mode: true,
        }
    }
}

impl Reporter for SimpleConsoleSpanReporter {
    fn report(&mut self, spans: Vec<SpanRecord>) {
        let mut sorted_spans = spans;
        sorted_spans.sort_by_key(|k| k.begin_time_unix_ns);
        for span in sorted_spans {
            if span.name == SKIP_THIS_SPAN {
                continue;
            }

            let prefix = if span.parent_id.0 == 0 {
                "ROOT"
            } else {
                "    "
            };
            let service_name = span
                .properties
                .iter()
                .find(|item| item.0 == SERVICE_NAME_KEY)
                .unwrap_or_else(|| panic!("Span was missing {SERVICE_NAME_KEY} attr!"))
                .1
                .to_string();
            // if self.in_collection_mode
            //     && (service_name == AppService::Db.to_string()
            //         || service_name == AppService::Fetch.to_string())
            // {
            //     continue;
            // }
            if self.in_collection_mode && (service_name == AppService::Db.to_string()) {
                continue;
            }
            let span_name = span.name;
            let human_duration = humanize_nanos(span.duration_ns);
            println!("{prefix} {service_name} {span_name}  took {human_duration}");
            let mut sorted_properties = span.properties;
            sorted_properties.sort_by_key(|prop| prop.0.to_string());
            for property in sorted_properties {
                if property.0 == SERVICE_NAME_KEY {
                    continue;
                }
                println!("       {}: {}", property.0, property.1);
            }
        }
    }
}

pub fn humanize_nanos(duration_ns: u64) -> String {
    let (complete_seconds, rem_nanos) = div_rem(duration_ns, 1_000_000_000);
    let complete_millis = rem_nanos / 1_000_000;
    if complete_millis == 0 {
        let complete_micros = duration_ns / 1_000;
        return format!("{complete_micros}micros");
    }
    if complete_seconds == 0 {
        return format!("{complete_millis}ms");
    }
    if complete_seconds < 60 {
        return format!("{complete_seconds}s {complete_millis}ms");
    }
    let (complete_minutes, rem_nanos) = div_rem(duration_ns, 60_000_000_000);
    let complete_seconds = rem_nanos / 1_000_000_000;
    format!("{complete_minutes}min {complete_seconds}s")
}

fn div_rem(numerator: u64, denominator: u64) -> (u64, u64) {
    (numerator / denominator, numerator % denominator)
}
