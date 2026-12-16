mod cargo;

use std::{sync::LazyLock, time::Instant};

use fluent_io::{command::OuchBinary, folder::Folder};

use crate::cargo::collect_cargo;

static OUCH: LazyLock<OuchBinary> =
    LazyLock::new(|| OuchBinary::find().expect("Must have ouch binary"));

static DATA_FOLDER: LazyLock<Folder> =
    LazyLock::new(|| Folder::new(std::env::var("DATA_FOLDER").unwrap_or("data".into())));

pub type CollectResult<T = ()> = Result<T, String>;

#[tokio::main]
async fn main() {
    println!("Hello from upac-collector");
    println!("Data folder: {}", *DATA_FOLDER);
    let cargo_start = Instant::now();
    println!("Collecting cargo:");
    collect_cargo()
        .await
        .unwrap_or_else(|err| panic!("Error collecting cargo: {err}"));
    println!("Collected cargo in {:.3}", cargo_start.elapsed().as_secs_f32());
}

