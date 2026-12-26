use std::path::Path;
use std::sync::{Arc, Mutex};

use lexledger_core::service::Core;

uniffi::setup_scaffolding!();

#[derive(Debug, uniffi::Error)]
pub enum BackendError {
    Open { code: String, message: String },
}

impl std::fmt::Display for BackendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open { code, message } => write!(f, "{code}: {message}"),
        }
    }
}

impl std::error::Error for BackendError {}

#[derive(uniffi::Object)]
pub struct Backend {
    core: Mutex<Core>,
}

#[uniffi::export]
impl Backend {
    #[uniffi::constructor]
    pub fn new(user_db: String, lexicon_db: String) -> Result<Arc<Self>, BackendError> {
        let core = Core::open(Path::new(&user_db), Path::new(&lexicon_db)).map_err(|error| {
            BackendError::Open {
                code: error.code.to_owned(),
                message: error.message,
            }
        })?;
        Ok(Arc::new(Self { core: Mutex::new(core) }))
    }

    pub fn call_json(&self, request: String) -> String {
        Core::shared_json(&self.core, &request)
    }
}
