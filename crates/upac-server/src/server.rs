use fastrace::{Span, collector::SpanContext, future::FutureExt};
use salvo::{
    cors::{Any, Cors},
    http::Method,
    oapi::naming::{FlexNamer, set_namer},
    prelude::*,
};
use upac_db::db_connections::get_read_db_conn;
use upac_tracing::{
    AppService, SERVICE_NAME_KEY, SKIP_THIS_SPAN, SimpleConsoleSpanReporter,
    start_child_span,
};

use crate::routes::api_endpoints;

const OAPI_JSON_FILE: &str = "openapi-spec.json";

pub async fn start_server() {
    let root_router = Router::new()
        .hoop(logging_middleware)
        .push(Router::with_path("health").get(health))
        .push(api_endpoints());

    set_namer(FlexNamer::new().short_mode(true));
    let oapi =
        OpenApi::new("UPAC API", env!("CARGO_PKG_VERSION")).merge_router(&root_router);

    maybe_generate_openapi_spec(&oapi);

    let oapi_file_endpoint = format!("api/{OAPI_JSON_FILE}");
    let router = root_router
        .unshift(oapi.into_router(oapi_file_endpoint.clone()))
        .unshift(
            RapiDoc::new(oapi_file_endpoint)
                .title("UPAC API Docs")
                .into_router("api"),
        );

    let _ = dotenvy::dotenv();
    get_read_db_conn().await;

    let port = std::env::var("PORT").unwrap_or("8765".into());
    let acceptor = TcpListener::new(format!("0.0.0.0:{port}")).bind().await;

    println!("Server listening on port: {}", port);
    println!("Route structure:");
    println!("{router:#?}");

    fastrace::set_reporter(
        SimpleConsoleSpanReporter::for_server(),
        fastrace::collector::Config::default(),
    );
    let cors = Cors::new()
        .allow_origin(Any)
        .allow_methods([Method::GET])
        .allow_headers(vec!["authorization", "api-version"])
        .into_handler();
    let service = Service::new(router).hoop(cors);
    Server::new(acceptor).serve(service).await;
    println!("Server exited!");
    fastrace::flush();
}

fn maybe_generate_openapi_spec(oapi: &OpenApi) {
    if let Some(first_arg) = std::env::args().nth(1)
        && first_arg == "genspec"
    {
        println!("Exporting openapi-spec...");
        let pretty_json = oapi
            .to_pretty_json()
            .expect("Can export spec to json")
            .replace("\"3.1.0\"", "\"3.0.3\"");
        let path = format!("./crates/upac-api-client/{OAPI_JSON_FILE}");
        std::fs::write(&path, pretty_json).expect("Can write json to file");
        println!("Saved openapi-spec to {path}");
        std::process::exit(0);
    }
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
                    ("request.method", method),
                    ("request.path", raw_path),
                    ("request.route", path_template),
                    (SERVICE_NAME_KEY, AppService::Api.to_string()),
                ]
            });

    for (key, values) in req.queries() {
        if values.len() == 1 {
            let k = format!("request.query_param.{}", key.clone());
            let v = values[0].clone();
            root_span.add_property(|| (k, v));
        } else {
            for (idx, value) in values.iter().enumerate() {
                let k = format!("request.query_param.{}.{}", key.clone(), idx);
                let v = value.clone();
                root_span.add_property(|| (k, v));
            }
        }
    }

    let endpoint_span = Span::enter_with_parent(SKIP_THIS_SPAN, &root_span);

    ctrl.call_next(req, depot, res).in_span(endpoint_span).await;

    let status = res
        .status_code
        .unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
        .as_str()
        .to_string();

    root_span.add_property(|| ("response.status_code", status));
    fastrace::flush();
}
