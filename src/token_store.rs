use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::Error;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AccessToken {
    #[serde(default)]
    pub token_type: String,
    pub access_token: String,
    /// Expiration as unix timestamp
    #[serde(default)]
    pub expires_in: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
}

pub trait TokenStore: Send + Sync {
    fn get(&self) -> Option<AccessToken>;
    fn persist(&self, token: &AccessToken) -> Result<(), Error>;
    fn remove(&self) -> Result<(), Error>;
}

#[derive(Default)]
pub struct MemoryTokenStore {
    token: Mutex<Option<AccessToken>>,
}

impl MemoryTokenStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl TokenStore for MemoryTokenStore {
    fn get(&self) -> Option<AccessToken> {
        self.token.lock().ok()?.clone()
    }

    fn persist(&self, token: &AccessToken) -> Result<(), Error> {
        *self.token.lock().map_err(|error| Error::TokenStore(error.to_string()))? = Some(token.clone());

        Ok(())
    }

    fn remove(&self) -> Result<(), Error> {
        *self.token.lock().map_err(|error| Error::TokenStore(error.to_string()))? = None;

        Ok(())
    }
}

pub struct FileTokenStore {
    path: PathBuf,
}

impl FileTokenStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
}

impl TokenStore for FileTokenStore {
    fn get(&self) -> Option<AccessToken> {
        let data = std::fs::read(&self.path).ok()?;

        serde_json::from_slice(&data).ok()
    }

    fn persist(&self, token: &AccessToken) -> Result<(), Error> {
        let data = serde_json::to_vec(token).map_err(Error::Serialize)?;

        std::fs::write(&self.path, data).map_err(|error| Error::TokenStore(error.to_string()))
    }

    fn remove(&self) -> Result<(), Error> {
        std::fs::remove_file(&self.path).map_err(|error| Error::TokenStore(error.to_string()))
    }
}
