//! `vizier.v1.Triggers`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::answer;
use super::{Api, body_field, input, pick, serve};
use crate::proto::{self, triggers_server::Triggers};
use vizier_core::service::triggers::TriggerInput;
use vizier_http::api::v1::agents::triggers::*;

pub struct TriggersRpcs(pub Api);

#[tonic::async_trait]
impl Triggers for TriggersRpcs {
    async fn approve_trigger(
        &self,
        request: Request<proto::ApproveTriggerRequest>,
    ) -> Result<Response<proto::ApproveTriggerResponse>, Status> {
        let (user, message) = self.0.caller(request, "approve_trigger").await?;
        // No triage model is an empty list in proto, where REST leaves the field out.
        let body: ApproveRequest = match message.triage_model.is_empty() {
            true => ApproveRequest { triage_model: None },
            false => input(&message, &["agent_id", "slug"])?,
        };
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            vizier_core::service::triggers::approve(
                &self.0.svc,
                &user,
                &agent_id,
                &slug,
                body.triage_model,
            )
            .await
        })
        .await
    }

    async fn create_trigger(
        &self,
        request: Request<proto::CreateTriggerRequest>,
    ) -> Result<Response<proto::CreateTriggerResponse>, Status> {
        let (user, message) = self.0.caller(request, "create_trigger").await?;
        let input: TriggerInput = input(&message, &["agent_id"])?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::triggers::create(&self.0.svc, &user, &agent_id, input).await
        })
        .await
    }

    async fn delete_trigger(
        &self,
        request: Request<proto::DeleteTriggerRequest>,
    ) -> Result<Response<proto::DeleteTriggerResponse>, Status> {
        let (user, message) = self.0.caller(request, "delete_trigger").await?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            match vizier_core::service::triggers::delete(&self.0.svc, &user, &agent_id, &slug).await
            {
                Ok(()) => Ok(()),
                Err(e) => Err(e),
            }
        })
        .await
    }

    async fn get_trigger(
        &self,
        request: Request<proto::GetTriggerRequest>,
    ) -> Result<Response<proto::GetTriggerResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_trigger").await?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            vizier_core::service::triggers::get(&self.0.svc, &user, &agent_id, &slug).await
        })
        .await
    }

    async fn get_trigger_run(
        &self,
        request: Request<proto::GetTriggerRunRequest>,
    ) -> Result<Response<proto::GetTriggerRunResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_trigger_run").await?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        let run_id = message.run_id;
        serve(async {
            vizier_core::service::triggers::run_detail(&self.0.svc, &user, &agent_id, &slug, run_id)
                .await
        })
        .await
    }

    async fn get_trigger_summary(
        &self,
        request: Request<proto::GetTriggerSummaryRequest>,
    ) -> Result<Response<proto::GetTriggerSummaryResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_trigger_summary").await?;
        let agent_id = message.agent_id;
        serve(async {
            vizier_core::service::triggers::summary(&self.0.svc, &user, &agent_id).await
        })
        .await
    }

    async fn list_trigger_events(
        &self,
        request: Request<proto::ListTriggerEventsRequest>,
    ) -> Result<Response<proto::ListTriggerEventsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_trigger_events").await?;
        let query: PageQuery = pick(&message, &["before", "before_id", "limit"])?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            vizier_core::service::triggers::events(
                &self.0.svc,
                &user,
                &agent_id,
                &slug,
                query.cursor(),
                query.limit,
            )
            .await
        })
        .await
    }

    async fn list_trigger_kinds(
        &self,
        request: Request<proto::ListTriggerKindsRequest>,
    ) -> Result<Response<proto::ListTriggerKindsResponse>, Status> {
        let (_, _) = self.0.caller(request, "list_trigger_kinds").await?;
        serve(async { Ok(vizier_core::service::triggers::kinds(&self.0.deps)) }).await
    }

    async fn list_trigger_runs(
        &self,
        request: Request<proto::ListTriggerRunsRequest>,
    ) -> Result<Response<proto::ListTriggerRunsResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_trigger_runs").await?;
        let query: PageQuery = pick(&message, &["before", "before_id", "limit"])?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            vizier_core::service::triggers::runs(
                &self.0.svc,
                &user,
                &agent_id,
                &slug,
                query.cursor(),
                query.limit,
            )
            .await
        })
        .await
    }

    async fn list_triggers(
        &self,
        request: Request<proto::ListTriggersRequest>,
    ) -> Result<Response<proto::ListTriggersResponse>, Status> {
        let (user, message) = self.0.caller(request, "list_triggers").await?;
        let agent_id = message.agent_id;
        serve(async { vizier_core::service::triggers::list(&self.0.svc, &user, &agent_id).await })
            .await
    }

    async fn receive_trigger_hook(
        &self,
        request: Request<proto::ReceiveTriggerHookRequest>,
    ) -> Result<Response<proto::ReceiveTriggerHookResponse>, Status> {
        use vizier_core::service::triggers::HookRefusal;
        let address = self.0.address(&request);
        // The sender's own headers, without gRPC's: its content type is the body's JSON.
        let mut headers: Vec<(String, String)> = request
            .metadata()
            .clone()
            .into_headers()
            .iter()
            .filter(|(name, _)| {
                !matches!(name.as_str(), "content-type" | "te" | "user-agent")
                    && !name.as_str().starts_with("grpc-")
            })
            .filter_map(|(name, value)| {
                Some((
                    name.as_str().to_ascii_lowercase(),
                    value.to_str().ok()?.to_string(),
                ))
            })
            .collect();
        headers.push(("content-type".into(), "application/json".into()));
        let (_, message) = self.0.maybe_caller(request, "receive_trigger_hook").await?;
        let push = vizier_core::triggers::PushRequest {
            headers,
            body: message.body,
            path_secret: None,
            received_at: vizier_core::time::now(),
        };
        let refused =
            |status: u16, text: &str| crate::status::status(&super::refusal_status(status, text));
        match vizier_core::service::triggers::receive_hook(
            &self.0.deps,
            &message.trigger_id,
            push,
            false,
        )
        .await
        {
            Ok(accepted) => answer(Ok(accepted)),
            Err(HookRefusal::Miss) => {
                // Shares and webhooks count misses in one bucket per address.
                let limiter = &self.0.limits.misses;
                if !limiter.check(&address) {
                    return Err(super::too_many(
                        limiter,
                        &address,
                        "Too many requests; try again later",
                    ));
                }
                Err(refused(404, "Not found"))
            }
            Err(HookRefusal::TooLarge) => Err(refused(413, "Too large")),
            Err(HookRefusal::UnsupportedType) => {
                Err(refused(415, "Send JSON, form-encoded or text"))
            }
            Err(HookRefusal::Unavailable) => Err(refused(503, "Unavailable")),
        }
    }

    async fn replace_trigger_secret(
        &self,
        request: Request<proto::ReplaceTriggerSecretRequest>,
    ) -> Result<Response<proto::ReplaceTriggerSecretResponse>, Status> {
        let (user, message) = self.0.caller(request, "replace_trigger_secret").await?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            vizier_core::service::triggers::replace_secret(&self.0.svc, &user, &agent_id, &slug)
                .await
        })
        .await
    }

    async fn test_trigger(
        &self,
        request: Request<proto::TestTriggerRequest>,
    ) -> Result<Response<proto::TestTriggerResponse>, Status> {
        let (user, message) = self.0.caller(request, "test_trigger").await?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            vizier_core::service::triggers::test(&self.0.svc, &user, &agent_id, &slug).await
        })
        .await
    }

    async fn update_trigger(
        &self,
        request: Request<proto::UpdateTriggerRequest>,
    ) -> Result<Response<proto::UpdateTriggerResponse>, Status> {
        let (user, message) = self.0.caller(request, "update_trigger").await?;
        let input: TriggerInput = body_field(&message)?;
        let agent_id = message.agent_id;
        let slug = message.slug;
        serve(async {
            vizier_core::service::triggers::update(&self.0.svc, &user, &agent_id, &slug, input)
                .await
        })
        .await
    }
}
