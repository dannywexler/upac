mod collect_cargo;
mod collector;
pub use collector::*;
use upac_db::db_connections::get_read_db_conn;
use upac_tracing::SimpleConsoleSpanReporter;

#[tokio::main]
async fn main() {
    let _ = dotenvy::dotenv();
    get_read_db_conn().await;
    fastrace::set_reporter(
        SimpleConsoleSpanReporter::for_collector(),
        fastrace::collector::Config::default(),
    );

    collect_all().await.unwrap_or_else(|collect_err| {
        fastrace::flush();
        panic!("ERROR collecting!\n{collect_err}");
    });
    fastrace::flush();
}
