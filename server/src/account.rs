//! `GET /me/data.zip` (#115): the signed-in User's own data, and `GET /people/{id}/data.zip`
//! (#116): HR's copy of an archived Employee's, zipped as it is read and streamed. Nothing is
//! written to disk or storage. Who may download is decided in `app::account`.

use crate::documents::{Docs, signed_in};
use app::{account, db::in_company};
use axum::{
    body::Body,
    extract::Path,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use std::io::{self, Write};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::Sender;
use tokio_stream::wrappers::ReceiverStream;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

type Chunk = Result<Vec<u8>, io::Error>;

/// What the zip writer writes into; `flush` hands it on to the response.
#[derive(Clone, Default)]
struct Pipe(Arc<Mutex<Vec<u8>>>);

impl Write for Pipe {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| io::Error::other("poisoned"))?
            .extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Pipe {
    async fn send(&self, tx: &Sender<Chunk>) -> io::Result<()> {
        let chunk = std::mem::take(&mut *self.0.lock().map_err(|_| io::Error::other("poisoned"))?);
        if chunk.is_empty() {
            return Ok(());
        }
        tx.send(Ok(chunk))
            .await
            .map_err(|_| io::Error::other("download closed"))
    }
}

async fn pack(
    d: &Docs,
    data: account::Export,
    tx: &Sender<Chunk>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let pipe = Pipe::default();
    let mut zip = ZipWriter::new_stream(pipe.clone());
    // shortcut: stored, not deflated; add the `deflate` feature if downloads get large
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (name, text) in data.files {
        zip.start_file(name, opts)?;
        zip.write_all(text.as_bytes())?;
        pipe.send(tx).await?;
    }
    for (name, key) in data.documents {
        let bytes = d.files.get(&key.into()).await?;
        zip.start_file(name, opts.large_file(bytes.len() > u32::MAX as usize))?;
        for part in bytes.chunks(64 * 1024) {
            zip.write_all(part)?;
            pipe.send(tx).await?;
        }
    }
    zip.finish()?;
    pipe.send(tx).await?;
    Ok(())
}

pub async fn download(d: Docs, headers: HeaderMap) -> Response {
    let Some((company, user)) = signed_in(&d.pool, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let data = in_company(&d.pool, &company, async |c| account::export(c, &user).await).await;
    stream(d, data, "my-data.zip")
}

pub async fn download_archived(d: Docs, Path(id): Path<String>, headers: HeaderMap) -> Response {
    let Some((company, user)) = signed_in(&d.pool, &headers).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let data = in_company(&d.pool, &company, async |c| {
        account::export_archived(c, &user, &id).await
    })
    .await;
    stream(d, data, "employee-data.zip")
}

fn stream(d: Docs, data: sqlx::Result<Option<account::Export>>, filename: &str) -> Response {
    let data = match data {
        Ok(Some(data)) => data,
        Ok(None) => return StatusCode::NOT_FOUND.into_response(),
        Err(e) => {
            tracing::error!(error = %e, "export data");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };
    let (tx, rx) = tokio::sync::mpsc::channel::<Chunk>(4);
    tokio::spawn(async move {
        if let Err(e) = pack(&d, data, &tx).await {
            tracing::error!(error = %e, "zip data");
            // ends the body in error, so the browser doesn't keep a truncated zip
            let _ = tx.send(Err(io::Error::other("zip failed"))).await;
        }
    });
    (
        [
            (header::CONTENT_TYPE, "application/zip"),
            (
                header::CONTENT_DISPOSITION,
                &format!("attachment; filename=\"{filename}\""),
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        Body::from_stream(ReceiverStream::new(rx)),
    )
        .into_response()
}
