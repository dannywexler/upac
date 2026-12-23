use fastrace::{Span, collector::SpanContext, future::FutureExt};
use salvo::prelude::*;
use upac_tracing::{
    AppService, SERVICE_NAME_KEY, SKIP_THIS_SPAN, SimpleConsoleSpanReporter,
    start_child_span,
};

use crate::routes::api_endpoints;

const OAPI_JSON_PATH: &str = "openapi.json";

pub async fn start_server() {
    let port = std::env::var("PORT").unwrap_or("8765".into());
    fastrace::set_reporter(
        SimpleConsoleSpanReporter::for_server(),
        fastrace::collector::Config::default(),
    );
    let root_router = Router::new()
        .hoop(logging_middleware)
        .push(Router::with_path("health").get(health))
        .push(api_endpoints());

    let oapi =
        OpenApi::new("UPAC API", env!("CARGO_PKG_VERSION")).merge_router(&root_router);

    let router = root_router
        .unshift(
            RapiDoc::new(OAPI_JSON_PATH)
                .title("UPAC API Docs")
                .into_router("api"),
        )
        .unshift(oapi.into_router(OAPI_JSON_PATH));

    let acceptor = TcpListener::new(format!("0.0.0.0:{port}")).bind().await;

    println!("Server listening on port: {}", port);
    println!("Route structure:");
    println!("{router:#?}");

    Server::new(acceptor).serve(router).await;
    println!("Server exited!");
    fastrace::flush();
}

#[endpoint]
async fn health() -> String {
    _ = start_child_span(AppService::Api, "health check");
    "Server is healthy".into()
}

#[salvo::handler]
async fn logging_middleware(
    ctrl: &mut FlowCtrl,
    depot: &mut Depot,
    req: &mut Request,
    res: &mut Response,
) {
    let method = req.method().to_string();
    let raw_path = req.uri().path().to_string();
    let path_template = format!("/{}", req.matched_path());

    let root_span =
        Span::root(format!("{method} {path_template}"), SpanContext::random())
            .with_properties(|| {
                [
                    ("http.request.route", path_template),
                    ("http.request.method", method),
                    ("http.request.path", raw_path),
                    (SERVICE_NAME_KEY, AppService::Api.to_string()),
                ]
            });

    let endpoint_span = Span::enter_with_parent(SKIP_THIS_SPAN, &root_span);

    ctrl.call_next(req, depot, res).in_span(endpoint_span).await;

    let status = res
        .status_code
        .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
        .as_str()
        .to_string();

    root_span.add_property(|| ("http.response.status_code", status));
    fastrace::flush();
}
