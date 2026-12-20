use std::{collections::HashMap, sync::LazyLock, time::Instant};

use fluent_io::{
    file::{FileActions, FluentFile},
    folder::{Folder, FolderActions},
};
use jiff::Timestamp;
use serde::Deserialize;
use upac_db::{cargo::CrateRow, git::GitRepoRow, welds_extras::MigraTable};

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
    let start = Instant::now();
    println!("download_crates_dump");
    CARGO_DUMP_FILE.download(CARGO_DUMP_URL).await.err_msg()?;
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
        .err_msg()?;
    for csv_file in FluentFile::find_all(CARGO_DUMP_FOLDER.clone())
        .filter(|ff| ff.ext().is_some_and(|ext| ext == "csv"))
    {
        csv_file
            .move_to(&csv_file.with_folder(CARGO_DATA_FOLDER.clone()))
            .err_msg()?;
    }
    println!(
        "extract_crates_dump Done in {:.3}",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

async fn collect_crates() -> CollectResult {
    let start = Instant::now();
    println!("collect_crates");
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
    println!("collected versions");

    let start_sql = Instant::now();
    println!("sql");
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

        let mut all_categories = parse_multi_values(&matching_version.categories);
        let mut all_keywords = parse_multi_values(&matching_version.keywords);

        let binary_names: Vec<_> = parse_multi_values(
            &matching_version.bin_names.clone().unwrap_or("{}".into()),
        )
        .collect();

        let documentation = if dump_crate.documentation != dump_crate.repository {
            dump_crate.documentation.clone()
        } else {
            None
        };

        let homepage = if dump_crate.homepage != dump_crate.repository {
            dump_crate.homepage.clone()
        } else {
            None
        };

        let maybe_git_repo_row = dump_crate
            .repository
            .as_ref()
            .and_then(|item| item.parse::<GitRepoRow>().ok());
        let repository_id = if let Some(git_repo) = maybe_git_repo_row {
            Some(git_repo.id)
        } else {
            None
        };
        let crate_row = CrateRow {
            all_time_downloads,
            category_1: all_categories.next(),
            category_2: all_categories.next(),
            category_3: all_categories.next(),
            category_4: all_categories.next(),
            category_5: all_categories.next(),
            date_created: dump_crate.created_at.into(),
            date_updated: dump_crate.updated_at.into(),
            description: dump_crate.description.clone(),
            documentation,
            has_binary: !binary_names.is_empty(),
            has_library,
            homepage,
            keyword_1: all_keywords.next(),
            keyword_2: all_keywords.next(),
            keyword_3: all_keywords.next(),
            keyword_4: all_keywords.next(),
            keyword_5: all_keywords.next(),
            name: dump_crate.name.clone(),
            recent_downloads,
            repository_id,
            version: matching_version.num.clone(),
        };
        CrateRow::upsert(dump_crate.name.clone(), crate_row.clone())
            .await
            .err_msg()?;
        if index % 40_000 == 0 {
            println!("Processed crate {index}");
            // println!("{crate_row:#?}")
        }
    }
    println!(
        "sql Done in {:.3}",
        start_sql.elapsed().as_secs_f32()
    );

    println!(
        "collect_crates Done in {:.3}",
        start.elapsed().as_secs_f32()
    );
    Ok(())
}

fn parse_multi_values(to_parse: &str) -> impl Iterator<Item = String> {
    to_parse
        .trim_matches('{')
        .trim_matches('}')
        .split(",")
        .map(|item| item.to_string())
        .filter(|item| !item.is_empty())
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
