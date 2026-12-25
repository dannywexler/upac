use dioxus::prelude::*;

use crate::components::input::Input;

#[derive(Debug, Clone, Copy)]
pub struct AppQueryParams {
    search_term: Signal<String>,
}

static APP_QUERY_PARAMS: GlobalSignal<AppQueryParams> =
    Signal::global(|| AppQueryParams {
        search_term: Signal::new(String::new()),
    });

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
    }
}
