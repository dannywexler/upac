mod cargo;

use std::{fmt::Display, sync::LazyLock};

use fluent_io::{command::OuchBinary, folder::Folder};
use upac_db::db_sync;
use upac_tracing::{AppService, SimpleConsoleSpanReporter, start_root_span};

use crate::cargo::collect_cargo;

static OUCH: LazyLock<OuchBinary> =
    LazyLock::new(|| OuchBinary::find().expect("Must have ouch binary"));

static DATA_FOLDER: LazyLock<Folder> =
    LazyLock::new(|| Folder::new(std::env::var("DATA_FOLDER").unwrap_or("data".into())));

pub type CollectResult<T = ()> = Result<T, String>;

pub trait CollectableResult<T> {
    fn err_msg(self) -> Result<T, String>;
}

impl<T, E: Display> CollectableResult<T> for Result<T, E> {
    fn err_msg(self) -> Result<T, String> {
        self.map_err(|e| e.to_string())
    }
}

#[tokio::main]
async fn main() {
    fastrace::set_reporter(
        SimpleConsoleSpanReporter,
        fastrace::collector::Config::default(),
    );

    println!("Hello from upac-collector");
    println!("Data folder: {}", *DATA_FOLDER);
    db_sync().await;
    collect_all()
        .await
        .unwrap_or_else(|collect_err| panic!("ERROR collecting!\n{collect_err}"));

    fastrace::flush();
}

async fn collect_all() -> CollectResult {
    let (_span, _guard) = start_root_span(AppService::Collect, "everything");
    collect_cargo().await?;

    Ok(())
}
