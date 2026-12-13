//! `vizier.v1.Apps`: generated from the REST handlers of the same operations.

use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};

use super::{Api, input, pick, serve};
use crate::proto::{self, apps_server::Apps};
use vizier_core::service::apps::AppChatRequest;
use vizier_core::service::apps::AppFileUpload;
use vizier_core::service::apps::AppFromPageRequest;
use vizier_core::service::apps::AppFunctionRequest;
use vizier_core::service::apps::AppQueryRequest;
use vizier_core::service::apps::CreateAppRequest;
use vizier_core::service::apps::SetAppDriverRequest;
use vizier_core::service::apps::UpdateAppRequest;
use vizier_http::api::v1::apps::*;

pub struct AppsRpcs(pub Api);

#[tonic::async_trait]
impl Apps for AppsRpcs {
    async fn add_app_file(
        &self,
        request: Request<proto::AddAppFileRequest>,
    ) -> Result<Response<proto::AddAppFileResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "add_app_file").await?;
        let body: AppFileUpload = input(&message, &["app_id"])?;
        let app_id = message.app_id;
        serve(async {
            vizier_core::service::apps::add_file(&self.0.svc, &user, &app_id, body).await
        })
        .await
    }

    async fn call_app_function(
        &self,
        request: Request<proto::CallAppFunctionRequest>,
    ) -> Result<Response<proto::CallAppFunctionResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "call_app_function").await?;
        let body: AppFunctionRequest = input(&message, &["app_id", "name"])?;
        let app_id = message.app_id;
        let name = message.name;
        serve(async {
            vizier_core::service::apps::call_function(&self.0.svc, &user, &app_id, &name, body)
                .await
        })
        .await
    }

    async fn create_app(
        &self,
        request: Request<proto::CreateAppRequest>,
    ) -> Result<Response<proto::CreateAppResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "create_app").await?;
        let body: CreateAppRequest = input(&message, &[])?;
        serve(async {
            let app = vizier_core::service::apps::create(&self.0.svc, &user, body).await?;
            Ok(app)
        })
        .await
    }

    async fn create_app_from_page(
        &self,
        request: Request<proto::CreateAppFromPageRequest>,
    ) -> Result<Response<proto::CreateAppFromPageResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "create_app_from_page").await?;
        let body: AppFromPageRequest = input(&message, &[])?;
        serve(async {
            let app = vizier_core::service::apps::from_page(&self.0.svc, &user, body).await?;
            Ok(app)
        })
        .await
    }

    async fn delete_app(
        &self,
        request: Request<proto::DeleteAppRequest>,
    ) -> Result<Response<proto::DeleteAppResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "delete_app").await?;
        let app_id = message.app_id;
        serve(async {
            vizier_core::service::apps::delete(&self.0.svc, &user, &app_id).await?;
            Ok(app_id)
        })
        .await
    }

    async fn download_app_database(
        &self,
        request: Request<proto::DownloadAppDatabaseRequest>,
    ) -> Result<Response<BoxStream<proto::BlobChunk>>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "download_app_database").await?;
        let (name, bytes) =
            vizier_core::service::apps::database_file(&self.0.svc, &user, &message.app_id)
                .await
                .map_err(|e| crate::status::status(&e))?;
        Ok(Response::new(super::blob::bytes(
            "application/vnd.sqlite3",
            Some(name),
            bytes,
        )))
    }

    async fn get_app(
        &self,
        request: Request<proto::GetAppRequest>,
    ) -> Result<Response<proto::GetAppResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "get_app").await?;
        let app_id = message.app_id;
        serve(async { vizier_core::service::apps::get(&self.0.svc, &user, &app_id).await }).await
    }

    async fn get_app_file(
        &self,
        request: Request<proto::GetAppFileRequest>,
    ) -> Result<Response<proto::GetAppFileResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "get_app_file").await?;
        let app_id = message.app_id;
        let file_id = message.file_id;
        serve(async {
            vizier_core::service::apps::file(&self.0.svc, &user, &app_id, &file_id).await
        })
        .await
    }

    async fn get_app_frame_ticket(
        &self,
        request: Request<proto::GetAppFrameTicketRequest>,
    ) -> Result<Response<proto::GetAppFrameTicketResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "get_app_frame_ticket").await?;
        let query: TicketQuery = pick(&message, &["version"])?;
        let app_id = message.app_id;
        serve(async {
            vizier_core::service::apps::frame_ticket(&self.0.svc, &user, &app_id, query.version)
                .await
        })
        .await
    }

    async fn get_removed_app(
        &self,
        request: Request<proto::GetRemovedAppRequest>,
    ) -> Result<Response<proto::GetRemovedAppResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "get_removed_app").await?;
        let app_id = message.app_id;
        serve(async { vizier_core::service::apps::removed(&self.0.svc, &user, &app_id).await })
            .await
    }

    async fn keep_app_file(
        &self,
        request: Request<proto::KeepAppFileRequest>,
    ) -> Result<Response<proto::KeepAppFileResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "keep_app_file").await?;
        let query: TopicQuery = pick(&message, &["topic"])?;
        let app_id = message.app_id;
        let file_id = message.file_id;
        serve(async {
            vizier_core::service::apps::keep_file(
                &self.0.svc,
                &user,
                &app_id,
                &file_id,
                query.topic,
            )
            .await
        })
        .await
    }

    async fn list_app_drivers(
        &self,
        request: Request<proto::ListAppDriversRequest>,
    ) -> Result<Response<proto::ListAppDriversResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "list_app_drivers").await?;
        let app_id = message.app_id;
        serve(async { vizier_core::service::apps::drivers(&self.0.svc, &user, &app_id).await })
            .await
    }

    async fn list_app_files(
        &self,
        request: Request<proto::ListAppFilesRequest>,
    ) -> Result<Response<proto::ListAppFilesResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "list_app_files").await?;
        let query: TopicQuery = pick(&message, &["topic"])?;
        let app_id = message.app_id;
        serve(async {
            vizier_core::service::apps::files(&self.0.svc, &user, &app_id, query.topic).await
        })
        .await
    }

    async fn list_app_schedules(
        &self,
        request: Request<proto::ListAppSchedulesRequest>,
    ) -> Result<Response<proto::ListAppSchedulesResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "list_app_schedules").await?;
        let app_id = message.app_id;
        serve(async { vizier_core::service::apps::schedules(&self.0.svc, &user, &app_id).await })
            .await
    }

    async fn list_app_tables(
        &self,
        request: Request<proto::ListAppTablesRequest>,
    ) -> Result<Response<proto::ListAppTablesResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "list_app_tables").await?;
        let app_id = message.app_id;
        serve(async { vizier_core::service::apps::tables(&self.0.svc, &user, &app_id).await }).await
    }

    async fn list_app_versions(
        &self,
        request: Request<proto::ListAppVersionsRequest>,
    ) -> Result<Response<proto::ListAppVersionsResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "list_app_versions").await?;
        let query: VersionsQuery = pick(&message, &["before", "limit"])?;
        let app_id = message.app_id;
        serve(async {
            vizier_core::service::apps::versions(
                &self.0.svc,
                &user,
                &app_id,
                query.before,
                query.limit,
            )
            .await
        })
        .await
    }

    async fn list_apps(
        &self,
        request: Request<proto::ListAppsRequest>,
    ) -> Result<Response<proto::ListAppsResponse>, Status> {
        self.0.apps_on()?;
        let (user, _) = self.0.caller(request, "list_apps").await?;
        serve(async { vizier_core::service::apps::list(&self.0.svc, &user).await }).await
    }

    async fn query_app_database(
        &self,
        request: Request<proto::QueryAppDatabaseRequest>,
    ) -> Result<Response<proto::QueryAppDatabaseResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "query_app_database").await?;
        let body: AppQueryRequest = input(&message, &["app_id"])?;
        let app_id = message.app_id;
        serve(async { vizier_core::service::apps::query(&self.0.svc, &user, &app_id, body).await })
            .await
    }

    async fn send_app_chat(
        &self,
        request: Request<proto::SendAppChatRequest>,
    ) -> Result<Response<proto::SendAppChatResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "send_app_chat").await?;
        let body: AppChatRequest = input(&message, &["app_id"])?;
        let app_id = message.app_id;
        serve(async {
            let sent =
                vizier_core::service::apps::send_chat(&self.0.svc, &user, &app_id, body).await?;
            Ok(sent)
        })
        .await
    }

    async fn set_app_driver(
        &self,
        request: Request<proto::SetAppDriverRequest>,
    ) -> Result<Response<proto::SetAppDriverResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "set_app_driver").await?;
        let body: SetAppDriverRequest = input(&message, &["app_id"])?;
        let app_id = message.app_id;
        serve(async {
            vizier_core::service::apps::set_driver(&self.0.svc, &user, &app_id, body).await
        })
        .await
    }

    async fn set_app_version(
        &self,
        request: Request<proto::SetAppVersionRequest>,
    ) -> Result<Response<proto::SetAppVersionResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "set_app_version").await?;
        let body: SetAppVersionRequest = input(&message, &["app_id"])?;
        let app_id = message.app_id;
        serve(async {
            vizier_core::service::apps::set_current(&self.0.svc, &user, &app_id, body.version).await
        })
        .await
    }

    async fn share_app_file(
        &self,
        request: Request<proto::ShareAppFileRequest>,
    ) -> Result<Response<proto::ShareAppFileResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "share_app_file").await?;
        let query: TopicQuery = pick(&message, &["topic"])?;
        let app_id = message.app_id;
        let file_id = message.file_id;
        serve(async {
            vizier_core::service::apps::share_file(
                &self.0.svc,
                &user,
                &app_id,
                &file_id,
                query.topic,
            )
            .await
        })
        .await
    }

    async fn update_app(
        &self,
        request: Request<proto::UpdateAppRequest>,
    ) -> Result<Response<proto::UpdateAppResponse>, Status> {
        self.0.apps_on()?;
        let (user, message) = self.0.caller(request, "update_app").await?;
        let body: UpdateAppRequest = input(&message, &["app_id"])?;
        let app_id = message.app_id;
        serve(async { vizier_core::service::apps::update(&self.0.svc, &user, &app_id, body).await })
            .await
    }
}
