//! `vizier.v1.Files`: uploads and downloads of chat files.

use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};
use vizier_core::service::files as service;

use super::{Api, answer, blob};
use crate::proto::{self, files_server::Files};

pub struct FilesRpcs(pub Api);

#[tonic::async_trait]
impl Files for FilesRpcs {
    async fn download_file(
        &self,
        request: Request<proto::DownloadFileRequest>,
    ) -> Result<Response<BoxStream<proto::BlobChunk>>, Status> {
        let (who, req) = self.0.caller(request, "download_file").await?;
        let ask = service::Ask { size: req.size, ..Default::default() };
        let download = service::download(&self.0.svc, &who, &req.file_id, &ask)
            .await
            .map_err(|e| crate::status::status(&e))?;
        let stream = blob::download(&download, req.range.as_deref(), None).await?;
        Ok(Response::new(stream))
    }

    async fn upload_file(
        &self,
        request: Request<proto::UploadFileRequest>,
    ) -> Result<Response<proto::UploadFileResponse>, Status> {
        let (who, req) = self.0.caller(request, "upload_file").await?;
        answer(service::upload(&self.0.svc, &who, &req.file, req.filename).await)
    }
}
