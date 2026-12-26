use std::{collections::HashMap, sync::LazyLock};

use fluent_io::{
    file::{FileActions, FluentFile},
    folder::{Folder, FolderActions},
};
use jiff::Timestamp;
use serde::Deserialize;
use upac_db::{
    UpsertOutcome, normalize_url,
    table::{cargo_tbl::CargoCrateRow, git_tbl::GitRepoId, upkg_tbl::UpkgRow},
    welds_extras::CrudTable,
};
use upac_tracing::{AppService, start_child_span, start_root_span};

use crate::{CollectResult, CollectableResult, Collector, DATA_FOLDER, OUCH};

static CARGO_DATA_FOLDER: LazyLock<Folder> =
    LazyLock::new(|| DATA_FOLDER.folder("cargo"));

static CARGO_DUMP_FOLDER: LazyLock<Folder> =
    LazyLock::new(|| CARGO_DATA_FOLDER.folder("dump"));

static CARGO_DUMP_FILE: LazyLock<FluentFile> = LazyLock::new(|| {
    FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), "dump", "tar.gz")
});

const CARGO_DUMP_URL: &str = "https://static.crates.io/db-dump.tar.gz";

pub struct CargoCollector;

impl Collector for CargoCollector {
    fn name(&self) -> &'static str {
        "Cargo"
    }

    async fn collect(&self) -> CollectResult<()> {
        let (_span, _guard) = start_root_span(AppService::Collect, "Cargo");
        download_crates_dump().await?;
        extract_crates_dump()?;
        collect_crates().await?;
        fastrace::flush();
        Ok(())
    }
}

async fn download_crates_dump() -> CollectResult {
    let _sp = start_child_span(AppService::Download, "Cargo crates dump");
    CARGO_DUMP_FILE
        .download(CARGO_DUMP_URL)
        .await
        .tried_to(|| "download crates dump file")?;
    println!("downloaded crates dump");
    Ok(())
}

fn extract_crates_dump() -> CollectResult {
    let _sp = start_child_span(AppService::Extract, "Cargo crates dump file");
    CARGO_DUMP_FILE
        .archive_decompress(OUCH.clone(), CARGO_DUMP_FOLDER.clone())
        .tried_to(|| "extract crates dump")?;
    for csv_file in FluentFile::find_all(CARGO_DUMP_FOLDER.clone())
        .filter(|ff| ff.ext().is_some_and(|ext| ext == "csv"))
    {
        csv_file
            .move_to(&csv_file.with_folder(CARGO_DATA_FOLDER.clone()))
            .tried_to(|| "Move csv file to cargo data folder")?;
    }
    println!("extracted crates dump");
    Ok(())
}

async fn collect_crates() -> CollectResult {
    let span = start_child_span(AppService::Collect, "Cargo crates");
    let mut crate_all_time_downloads_map = HashMap::<i64, i64>::new();
    let mut crate_recent_downloads_map = HashMap::<i64, i64>::new();
    let mut crate_version_map = HashMap::<i64, DumpVersion>::new();
    let mut version_downloads_map = HashMap::<i64, i64>::new();
    let mut total_inserted: u64 = 0;
    let mut total_updated: u64 = 0;
    let mut total_equal: u64 = 0;

    for version_download_item in
        FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), "version_downloads", "csv")
            .read_to_structs::<DumpVersionDownload>()
            .tried_to(|| "read version_downloads.csv")?
    {
        let version_download_item =
            version_download_item.tried_to(|| "parse version_downloads.csv item")?;
        *version_downloads_map
            .entry(version_download_item.version_id)
            .or_default() += version_download_item.downloads;
    }
    println!("collected version_downloads");

    for dump_version in
        FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), "versions", "csv")
            .read_to_structs::<DumpVersion>()
            .tried_to(|| "read versions.csv")?
    {
        let dump_version = dump_version.tried_to(|| "read versions.csv item")?;
        *crate_all_time_downloads_map
            .entry(dump_version.crate_id)
            .or_default() += dump_version.downloads;

        if let Some(recent_version_downloads) =
            version_downloads_map.get(&dump_version.id)
        {
            *crate_recent_downloads_map
                .entry(dump_version.crate_id)
                .or_default() += recent_version_downloads
        }

        if let Some(existing_version) = crate_version_map.get(&dump_version.crate_id)
            && dump_version.updated_at < existing_version.updated_at
        {
            continue;
        }
        crate_version_map.insert(dump_version.crate_id, dump_version.clone());
    }
    println!("collected versions");

    for (index, dump_crate) in
        FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), "crates", "csv")
            .read_to_structs::<DumpCrate>()
            .tried_to(|| "read crates.csv")?
            .enumerate()
    {
        let dump_crate = dump_crate.tried_to(|| "read crates.csv item")?;
        let matching_version = crate_version_map
            .get(&dump_crate.id)
            .ok_or_else(|| format!("Missing crate {} in map", dump_crate.id))?;

        let all_time_downloads = *crate_all_time_downloads_map
            .get(&dump_crate.id)
            .ok_or_else(|| format!("Missing crate {} in map", dump_crate.id))?;

        let recent_downloads =
            *crate_recent_downloads_map.get(&dump_crate.id).unwrap_or(&0);

        let is_library = matching_version
            .has_lib
            .as_ref()
            .is_some_and(|has_lib| has_lib == "t");

        let binary_names: Vec<_> = parse_multi_values(
            &matching_version.bin_names.clone().unwrap_or("{}".into()),
        )
        .collect();
        let has_binary = !binary_names.is_empty();

        let mut categories = parse_multi_values(&matching_version.categories);
        let mut keywords = parse_multi_values(&matching_version.keywords);

        let description = if let Some(descrip) = dump_crate.description {
            let desc = descrip.trim();
            if desc.is_empty() {
                None
            } else {
                Some(desc.to_string())
            }
        } else {
            None
        };

        let repository_id = dump_crate
            .repository
            .and_then(|item| item.parse::<GitRepoId>().ok());

        let crate_row = CargoCrateRow {
            all_time_downloads,
            binary_01: binary_names.first().map(|item| item.to_owned()),
            binary_02: binary_names.get(1).map(|item| item.to_owned()),
            binary_03: binary_names.get(2).map(|item| item.to_owned()),
            binary_04: binary_names.get(3).map(|item| item.to_owned()),
            binary_05: binary_names.get(4).map(|item| item.to_owned()),
            binary_06: binary_names.get(5).map(|item| item.to_owned()),
            binary_07: binary_names.get(6).map(|item| item.to_owned()),
            binary_08: binary_names.get(7).map(|item| item.to_owned()),
            binary_09: binary_names.get(8).map(|item| item.to_owned()),
            binary_10: binary_names.get(9).map(|item| item.to_owned()),
            category_1: categories.next(),
            category_2: categories.next(),
            category_3: categories.next(),
            category_4: categories.next(),
            category_5: categories.next(),
            date_created: dump_crate.created_at.into(),
            date_updated: dump_crate.updated_at.into(),
            description,
            documentation_url: normalize_cargo_url(dump_crate.documentation),
            has_binary,
            homepage_url: normalize_cargo_url(dump_crate.homepage),
            is_library,
            keyword_1: keywords.next(),
            keyword_2: keywords.next(),
            keyword_3: keywords.next(),
            keyword_4: keywords.next(),
            keyword_5: keywords.next(),
            name: dump_crate.name.clone(),
            recent_downloads,
            repository_id,
            version: matching_version.num.clone(),
        };

        let outcome = UpkgRow::upsert(crate_row.clone()).await.tried_to(|| {
            let pretty_crate =
                serde_json::to_string_pretty(&crate_row).unwrap_or_else(|err_msg| {
                    format!("Couldnt stringify cargo crate row to json: {err_msg}")
                });
            format!("upsert cargo crate: {}", pretty_crate)
        })?;
        match outcome {
            UpsertOutcome::Inserted => total_inserted += 1,
            UpsertOutcome::Updated => total_updated += 1,
            UpsertOutcome::Equal => total_equal += 1,
        };

        if index % 40_000 == 0 {
            println!("Processed crate {index}");
            // println!("{crate_row:#?}")
        }
    }
    let total_crates = total_inserted + total_updated + total_equal;
    span.collect_attr("cargo.total_inserted", total_inserted);
    span.collect_attr("cargo.total_updated", total_updated);
    span.collect_attr("cargo.total_equal", total_equal);
    span.collect_attr("collect.cargo.total_crates", total_crates);

    Ok(())
}

fn parse_multi_values(to_parse: &str) -> impl Iterator<Item = String> {
    let mut all_items: Vec<_> = to_parse
        .trim_matches('{')
        .trim_matches('}')
        .split(",")
        .map(|item| item.trim_matches('"').to_string())
        .filter(|item| !item.is_empty() && item != "null" && item != "...")
        .collect();
    all_items.sort();
    all_items.into_iter()
}

fn normalize_cargo_url(raw_documentation: Option<String>) -> Option<String> {
    let normalized_url = raw_documentation.map(normalize_url);
    if let Some(norm_url) = normalized_url {
        if norm_url.starts_with("crates.io") || norm_url.starts_with("docs.rs") {
            return None;
        }
        return Some(norm_url);
    }
    None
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
#[derive(Debug, Deserialize, Clone)]
struct DumpVersion {
    pub bin_names: Option<String>,
    pub categories: String,
    pub crate_id: i64,
    pub downloads: i64,
    pub features: String,
    pub has_lib: Option<String>, // "f" or "t"
    pub id: i64,
    pub keywords: String,
    pub num: String,
    pub updated_at: Timestamp,
}

#[allow(unused)]
#[derive(Debug, Deserialize, Clone)]
struct DumpVersionDownload {
    pub downloads: i64,
    pub version_id: i64,
}
