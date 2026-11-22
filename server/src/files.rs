//! File storage for Documents (TRD §12): an S3-compatible store, or a local folder in
//! development. Bytes never live in Postgres.

use object_store::{
    Error, ObjectStore, ObjectStoreExt, aws::AmazonS3Builder, local::LocalFileSystem, path::Path,
};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Files(Arc<dyn ObjectStore>);

// shortcut: no caller until Documents (M3); the methods are exercised by the tests below.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Documents (M3) are the first caller")
)]
impl Files {
    /// Settings come from the environment only (TRD §15): the object store when `AWS_BUCKET`
    /// is set (with the other `AWS_*` settings), otherwise the folder `FILES_DIR`.
    pub fn from_env() -> Result<Self, Box<dyn std::error::Error>> {
        if std::env::var_os("AWS_BUCKET").is_some() {
            return Ok(Self(Arc::new(AmazonS3Builder::from_env().build()?)));
        }
        let dir = std::env::var("FILES_DIR")
            .map_err(|_| "set AWS_BUCKET (object store) or FILES_DIR (local folder)")?;
        Self::local(&dir)
    }

    fn local(dir: &str) -> Result<Self, Box<dyn std::error::Error>> {
        std::fs::create_dir_all(dir)?;
        Ok(Self(Arc::new(LocalFileSystem::new_with_prefix(dir)?)))
    }

    /// A new random key under the Company, never derived from the uploaded filename.
    pub fn new_key(company_id: uuid::Uuid) -> Path {
        Path::from(format!("{company_id}/{}", uuid::Uuid::new_v4()))
    }

    pub async fn put(&self, key: &Path, bytes: Vec<u8>) -> object_store::Result<()> {
        self.0.put(key, bytes.into()).await.map(|_| ())
    }

    pub async fn get(&self, key: &Path) -> object_store::Result<Vec<u8>> {
        Ok(self.0.get(key).await?.bytes().await?.to_vec())
    }

    /// Deleting a missing key succeeds, so the Purge can retry a deletion that half-finished.
    pub async fn delete(&self, key: &Path) -> object_store::Result<()> {
        match self.0.delete(key).await {
            Err(Error::NotFound { .. }) => Ok(()),
            r => r,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn round_trip(files: Files) {
        let company = uuid::Uuid::new_v4();
        let key = Files::new_key(company);
        assert!(key.as_ref().starts_with(&format!("{company}/")));

        let bytes: Vec<u8> = (0..=255).cycle().take(300_000).collect();
        files.put(&key, bytes.clone()).await.unwrap();
        assert_eq!(files.get(&key).await.unwrap(), bytes);

        files.delete(&key).await.unwrap();
        assert!(matches!(files.get(&key).await, Err(Error::NotFound { .. })));
        files.delete(&key).await.unwrap(); // already gone: still fine
    }

    #[tokio::test]
    async fn local_folder_round_trip() {
        let dir = std::env::temp_dir().join(format!("hrms-files-{}", uuid::Uuid::new_v4()));
        round_trip(Files::local(dir.to_str().unwrap()).unwrap()).await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Runs only when `AWS_BUCKET` and its settings are present, so the default suite stays offline.
    #[tokio::test]
    async fn object_store_round_trip() {
        if std::env::var_os("AWS_BUCKET").is_none() {
            eprintln!("skipped: AWS_BUCKET not set");
            return;
        }
        round_trip(Files::from_env().unwrap()).await;
    }
}
