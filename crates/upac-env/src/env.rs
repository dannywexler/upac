use std::sync::LazyLock;

use fluent_io::folder::Folder;

#[allow(non_snake_case)]
struct CommonEnv {
    pub CACHE_HOURS: u64,
    pub DATA_FOLDER: Folder,
    pub LOGS_ENDPOINT: String,
    pub PRIMARY_DATABASE_URL: String,
}

impl CommonEnv {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();
        Self {
            CACHE_HOURS: must_have_u64_env_var("UPAC_CACHE_HOURS"),
            DATA_FOLDER: Folder::new(must_have_env_var("UPAC_DATA_FOLDER")),
            LOGS_ENDPOINT: must_have_env_var("UPAC_LOGS_ENDPOINT"),
            PRIMARY_DATABASE_URL: must_have_env_var("PRIMARY_DATABASE_URL"),
        }
    }
}

#[allow(non_snake_case)]
pub struct ServerEnv {
    pub CACHE_HOURS: u64,
    pub DATA_FOLDER: Folder,
    pub LOGS_ENDPOINT: String,
    pub PRIMARY_DATABASE_URL: String,
}

#[allow(non_snake_case)]
pub struct CollectEnv {
    pub CACHE_HOURS: u64,
    pub DATA_FOLDER: Folder,
    pub GITHUB_TOKEN: String,
    pub LOGS_ENDPOINT: String,
    pub PRIMARY_DATABASE_URL: String,
}

pub static SERVER_ENV: LazyLock<ServerEnv> = LazyLock::new(|| {
    let CommonEnv {
        CACHE_HOURS,
        DATA_FOLDER,
        LOGS_ENDPOINT,
        PRIMARY_DATABASE_URL,
    } = CommonEnv::from_env();
    ServerEnv {
        CACHE_HOURS,
        DATA_FOLDER,
        LOGS_ENDPOINT,
        PRIMARY_DATABASE_URL,
    }
});

pub static COLLECT_ENV: LazyLock<CollectEnv> = LazyLock::new(|| {
    let CommonEnv {
        CACHE_HOURS,
        DATA_FOLDER,
        LOGS_ENDPOINT,
        PRIMARY_DATABASE_URL,
    } = CommonEnv::from_env();
    CollectEnv {
        CACHE_HOURS,
        DATA_FOLDER,
        GITHUB_TOKEN: must_have_env_var("GITHUB_TOKEN"),
        LOGS_ENDPOINT,
        PRIMARY_DATABASE_URL,
    }
});

fn must_have_env_var(key: &str) -> String {
    std::env::var(key)
        .unwrap_or_else(|err| panic!("ERROR reading environment variable {key}: {err}"))
}

fn must_have_u64_env_var(key: &str) -> u64 {
    must_have_env_var(key).parse::<u64>().unwrap_or_else(|err| {
        panic!("ERROR parsing environment variable {key} as u64: {err}")
    })
}
