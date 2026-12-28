use std::{fmt::Display, sync::LazyLock};

use fluent_io::folder::Folder;

#[allow(non_snake_case)]
pub struct AppEnv {
    pub DATA_FOLDER: Folder,
    pub LOGS_ENDPOINT: String,
}

impl Display for AppEnv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AppEnv loaded successfully")
    }
}

pub static APP_ENV: LazyLock<AppEnv> = LazyLock::new(|| {
    let _ = dotenvy::dotenv();
    println!("APP_ENV loading");
    AppEnv {
        DATA_FOLDER: Folder::new(std::env::var("DATA_FOLDER").unwrap_or("data".into())),
        LOGS_ENDPOINT: must_have_env_var("UPAC_LOGS_ENDPOINT"),
    }
});

#[allow(non_snake_case)]
pub struct CollectEnv {
    pub GITHUB_TOKEN: String,
}

pub static COLLECT_ENV: LazyLock<CollectEnv> = LazyLock::new(|| {
    let _ = dotenvy::dotenv();
    CollectEnv {
        GITHUB_TOKEN: must_have_env_var("GITHUB_TOKEN"),
    }
});

fn must_have_env_var(key: &str) -> String {
    std::env::var(key)
        .unwrap_or_else(|err| panic!("ERROR reading environment variable {key}: {err}"))
}
