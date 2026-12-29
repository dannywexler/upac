pub mod reporters;
pub mod tracing;
use fastrace::collector::Config;
pub use reporters::*;
use reqwest::blocking::Client;
pub use tracing::*;

use crate::reporters::seq_reporter::SeqSpanReporter;

pub const SERVICE_NAME_KEY: &str = "service.name";
pub const SKIP_THIS_SPAN: &str = "SKIP_THIS_SPAN";
pub const EXCEPTION_KEY: &str = "exception";

pub fn init_tracing() {
    let client = std::thread::spawn(Client::new)
        .join()
        .expect("Must be able to build reqwest HTTP client");
    fastrace::set_reporter(SeqSpanReporter::new(client), Config::default());
}
