use crate::storage;
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};

const FILE: &str = "discord-account.json";

#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Account {
    pub id: String,
    pub username: String,
}

impl Account {
    pub fn valid(&self) -> bool {
        super::valid_id(&self.id)
            && !self.username.trim().is_empty()
            && self.username.len() <= 128
            && !self.username.chars().any(char::is_control)
    }

    pub fn load(root: &Path) -> Option<Self> {
        let file = root.join(FILE);
        let meta = file.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 1024 {
            return None;
        }
        let account: Self = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
        account.valid().then_some(account)
    }

    #[cfg(test)]
    pub fn test_user() -> Self {
        Self {
            id: "123456789012345678".into(),
            username: "listener".into(),
        }
    }
}

pub(super) fn save(root: &Path, account: Option<&Account>) -> io::Result<()> {
    let file = root.join(FILE);
    match account {
        Some(user) => storage::write(&file, &serde_json::to_vec(user)?),
        None => storage::forget(&file),
    }
}
