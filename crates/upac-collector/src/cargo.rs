use std::{sync::LazyLock, time::Instant};

use fluent_io::{
    file::{FileActions, FluentFile},
    folder::{Folder, FolderActions},
};
use jiff::Timestamp;
use serde::{Deserialize, de::DeserializeOwned};
use upac_db::cargo::CrateRow;

use crate::{CollectResult, DATA_FOLDER, OUCH};

static CARGO_DATA_FOLDER: LazyLock<Folder> =
    LazyLock::new(|| DATA_FOLDER.folder("cargo"));

static CARGO_DUMP_FOLDER: LazyLock<Folder> =
    LazyLock::new(|| CARGO_DATA_FOLDER.folder("dump"));

static CARGO_DUMP_FILE: LazyLock<FluentFile> = LazyLock::new(|| {
    FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), "dump", "tar.gz")
});
const CARGO_DUMP_URL: &str = "https://static.crates.io/db-dump.tar.gz";

pub async fn collect_cargo() -> CollectResult {
    download_crates_dump().await?;
    extract_crates_dump()?;
    collect_crates()?;
    Ok(())
}

async fn download_crates_dump() -> CollectResult {
    let start = Instant::now();
    println!("download_crates_dump");
    CARGO_DUMP_FILE
        .download(CARGO_DUMP_URL)
        .await
        .map_err(|e| e.to_string())?;
    println!(
        "download_crates_dump Done in {:.3}",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

fn extract_crates_dump() -> CollectResult {
    let start = Instant::now();
    println!("extract_crates_dump");
    CARGO_DUMP_FILE
        .archive_decompress(OUCH.clone(), CARGO_DUMP_FOLDER.clone())
        .map_err(|i| i.to_string())?;
    for csv_file in FluentFile::find_all(CARGO_DUMP_FOLDER.clone())
        .filter(|ff| ff.ext().is_some_and(|ext| ext == "csv"))
    {
        csv_file
            .move_to(&csv_file.with_folder(CARGO_DATA_FOLDER.clone()))
            .map_err(|i| i.to_string())?;
    }
    println!(
        "extract_crates_dump Done in {:.3}",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

fn load_csv<T: DeserializeOwned>(name: &str) -> CollectResult<Vec<T>> {
    let mut valid_items = vec![];
    for item in FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), name, "csv")
        .read_to_structs::<T>()
        .map_err(|i| i.to_string())?
    {
        match item {
            Ok(valid_item) => valid_items.push(valid_item),
            Err(invalid_item) => return Err(invalid_item.to_string()),
        }
    }
    Ok(valid_items)
}

fn collect_crates() -> CollectResult {
    let start = Instant::now();
    println!("collect_crates");
    let dump_crates = load_csv::<DumpCrate>("crates")?;
    let first_crate = dump_crates.first().unwrap();
    println!("{first_crate:#?}");
    let dump_versions = load_csv::<DumpVersion>("versions")?;
    let first_version = dump_versions.first().unwrap();
    println!("{first_version:#?}");
    for dump_crate in dump_crates {
        let crate_row = CrateRow {
            date_created: dump_crate.created_at.into(),
            ..Default::default()
        };
        println!("crate_row: {crate_row:#?}");
    }
    println!(
        "collect_crates Done in {:.3}",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

#[allow(unused)]
#[derive(Debug, Deserialize)]
struct DumpCrate {
    pub created_at: Timestamp,
    pub description: Option<String>,
    pub documentation: Option<String>,
    pub homepage: Option<String>,
    pub id: i64,
    pub name: String,
    pub repository: Option<String>,
    pub updated_at: Timestamp,
}

#[allow(unused)]
#[derive(Debug, Deserialize)]
struct DumpVersion {
    pub bin_names: Option<String>,
    pub categories: String,
    pub crate_id: i64,
    pub downloads: i64,
    pub features: String,
    pub has_lib: Option<String>, // "f" or "t"
    pub keywords: String,
    pub num: String,
    pub yanked: String, // "f" or "t"
}
