use std::{collections::HashMap, sync::LazyLock};

use fluent_io::{
    file::{FileActions, FluentFile},
    folder::{Folder, FolderActions},
};
use jiff::Timestamp;
use serde::Deserialize;
use upac_db::{
    normalize_url,
    table::{
        cargo_tbl::CargoCrateRow,
        git_tbl::GitRepoId,
        upkg_binaries_tbl::UpkgBinaryRow,
        upkg_keywords_tbl::UpkgKeywordRow,
        upkg_tbl::{EMPTY_SCOPE, PM_CARGO, UpkgRow, UpkgRowPk},
    },
    welds_extras::MigraTable,
};
use upac_tracing::{AppService, start_child_span};

use crate::{CollectResult, CollectableResult, DATA_FOLDER, OUCH};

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
    collect_crates().await?;
    Ok(())
}

async fn download_crates_dump() -> CollectResult {
    _ = start_child_span(AppService::Download, "Cargo crates dump");
    CARGO_DUMP_FILE.download(CARGO_DUMP_URL).await.err_msg()?;
    Ok(())
}

fn extract_crates_dump() -> CollectResult {
    _ = start_child_span(AppService::Extract, "Cargo crates dump file");
    CARGO_DUMP_FILE
        .archive_decompress(OUCH.clone(), CARGO_DUMP_FOLDER.clone())
        .err_msg()?;
    for csv_file in FluentFile::find_all(CARGO_DUMP_FOLDER.clone())
        .filter(|ff| ff.ext().is_some_and(|ext| ext == "csv"))
    {
        csv_file
            .move_to(&csv_file.with_folder(CARGO_DATA_FOLDER.clone()))
            .err_msg()?;
    }
    Ok(())
}

async fn collect_crates() -> CollectResult {
    let mut span = start_child_span(AppService::Collect, "Cargo crates");
    let mut crate_all_time_downloads_map = HashMap::<i64, i64>::new();
    let mut crate_recent_downloads_map = HashMap::<i64, i64>::new();
    let mut crate_version_map = HashMap::<i64, DumpVersion>::new();
    let mut version_downloads_map = HashMap::<i64, i64>::new();

    for version_download_item in
        FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), "version_downloads", "csv")
            .read_to_structs::<DumpVersionDownload>()
            .err_msg()?
    {
        let version_download_item = version_download_item.err_msg()?;
        *version_downloads_map
            .entry(version_download_item.version_id)
            .or_default() += version_download_item.downloads;
    }
    println!("collected version_downloads");

    for dump_version in
        FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), "versions", "csv")
            .read_to_structs::<DumpVersion>()
            .err_msg()?
    {
        let dump_version = dump_version.err_msg()?;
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

    let mut total_crates: u64 = 0;
    for (index, dump_crate) in
        FluentFile::new_with_ext(CARGO_DATA_FOLDER.clone(), "crates", "csv")
            .read_to_structs::<DumpCrate>()
            .err_msg()?
            .enumerate()
    {
        let dump_crate = dump_crate.err_msg()?;
        let matching_version = crate_version_map
            .get(&dump_crate.id)
            .ok_or_else(|| format!("Missing crate {} in map", dump_crate.id))?;

        let all_time_downloads = *crate_all_time_downloads_map
            .get(&dump_crate.id)
            .ok_or_else(|| format!("Missing crate {} in map", dump_crate.id))?;

        let recent_downloads =
            *crate_recent_downloads_map.get(&dump_crate.id).unwrap_or(&0);

        let has_library = matching_version
            .has_lib
            .as_ref()
            .is_some_and(|has_lib| has_lib == "t");

        let binary_names: Vec<_> = parse_multi_values(
            &matching_version.bin_names.clone().unwrap_or("{}".into()),
        )
        .collect();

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

        let upkg_row = UpkgRow {
            pm: PM_CARGO.to_string(),
            scope: EMPTY_SCOPE.to_string(),
            name: dump_crate.name.clone(),
            date_updated: dump_crate.updated_at.into(),
            description,
            documentation_url: normalize_cargo_url(dump_crate.documentation),
            homepage_url: normalize_cargo_url(dump_crate.homepage),
            repository_id,
            version: matching_version.num.clone(),
        };
        let upkgpk = UpkgRowPk::cargo(dump_crate.name.clone());
        UpkgRow::upsert(upkgpk.clone(), upkg_row).await.err_msg()?;

        let crate_row = CargoCrateRow {
            name: dump_crate.name.clone(),
            all_time_downloads,
            date_created: dump_crate.created_at.into(),
            has_binary: !binary_names.is_empty(),
            has_library,
            recent_downloads,
        };
        CargoCrateRow::upsert(dump_crate.name.clone(), crate_row.clone())
            .await
            .err_msg()?;

        for binary_name in binary_names {
            let bin = UpkgBinaryRow {
                pm: PM_CARGO.to_string(),
                scope: EMPTY_SCOPE.to_string(),
                upkg_name: dump_crate.name.clone(),
                binary_name,
            };
            UpkgBinaryRow::upsert(bin.clone(), bin).await.err_msg()?;
        }

        for keyword_name in parse_multi_values(&matching_version.categories) {
            let kw = UpkgKeywordRow {
                pm: PM_CARGO.to_string(),
                scope: EMPTY_SCOPE.to_string(),
                upkg_name: dump_crate.name.clone(),
                keyword_name,
            };
            UpkgKeywordRow::upsert(kw.clone(), kw).await.err_msg()?;
        }
        for keyword_name in parse_multi_values(&matching_version.keywords) {
            let kw = UpkgKeywordRow {
                pm: PM_CARGO.to_string(),
                scope: EMPTY_SCOPE.to_string(),
                upkg_name: dump_crate.name.clone(),
                keyword_name,
            };
            UpkgKeywordRow::upsert(kw.clone(), kw).await.err_msg()?;
        }

        if index % 40_000 == 0 {
            println!("Processed crate {index}");
            // println!("{crate_row:#?}")
        }
        total_crates += 1;
    }
    span.add_attr("collected_cargo_crates", total_crates);

    Ok(())
}

fn parse_multi_values(to_parse: &str) -> impl Iterator<Item = String> {
    to_parse
        .trim_matches('{')
        .trim_matches('}')
        .split(",")
        .map(|item| item.trim_matches('"').to_string())
        .filter(|item| !item.is_empty() && item != "null" && item != "...")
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
