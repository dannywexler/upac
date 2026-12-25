use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use dioxus::prelude::*;
use upac_api_client::Client;

use crate::components::input::Input;

#[derive(Debug, Clone, Copy)]
pub struct AppQueryParams {
    search_term: Signal<String>,
}

static APP_QUERY_PARAMS: GlobalSignal<AppQueryParams> =
    Signal::global(|| AppQueryParams {
        search_term: Signal::new(String::new()),
    });

static CLIENT: LazyLock<Client> =
    LazyLock::new(|| Client::new("http://localhost:8765").expect("Can make client"));

#[component]
pub fn Website() -> Element {
    let mut search_term = APP_QUERY_PARAMS().search_term;
    rsx! {
        p { "Current search term: {search_term}" }
        Input {
            placeholder: "Enter search term...",
            value: search_term(),
            oninput: move |e: FormEvent| search_term.set(e.value()),
        }
        FetchedCargoCratesView {}
    }
}

#[component]
pub fn FetchedCargoCratesView() -> Element {
    let crates_resource = use_resource(move || async move {
        let st = APP_QUERY_PARAMS().search_term;
        let st = st();
        let st = if st.is_empty() {
            None
        } else {
            Some(st.as_str())
        };
        CLIENT.find_crates(None, None, st).await
    });
    rsx! {

        match &*crates_resource.read_unchecked() {
            None => rsx! {
                p { "Loading" }
            },
            Some(Err(_)) => rsx! {
                p { "Error" }
            },
            Some(Ok(items)) => rsx! {
                for item in items.iter() {
                    UpkgRowView {
                        name: item.name.clone(),
                        description: item.description.clone(),
                        date_updated: item.date_updated,
                    }
                }
            },
        }
    }
}

#[component]
pub fn UpkgRowView(
    name: String,
    description: Option<String>,
    date_updated: DateTime<Utc>,
) -> Element {
    let formatted_date = format!("{date_updated}")[0..10].to_string();
    let desc = description.unwrap_or_default();
    rsx! {
        span { class: "flex gap-3",
            p { "{name}" }
            p { "{desc}" }
            p { "{formatted_date}" }
        }
    }
}
