//! `vizier.v1.People`: generated from the REST handlers of the same operations.

use tonic::{Request, Response, Status};

use super::{Api, serve};
use crate::proto::{self, people_server::People};
use vizier_core::service::people;

pub struct PeopleRpcs(pub Api);

#[tonic::async_trait]
impl People for PeopleRpcs {
    async fn get_person_card(
        &self,
        request: Request<proto::GetPersonCardRequest>,
    ) -> Result<Response<proto::GetPersonCardResponse>, Status> {
        let (user, message) = self.0.caller(request, "get_person_card").await?;
        serve(people::card(&self.0.svc, &user, &message.user_id)).await
    }

    async fn list_people(
        &self,
        request: Request<proto::ListPeopleRequest>,
    ) -> Result<Response<proto::ListPeopleResponse>, Status> {
        let (_, message) = self.0.caller(request, "list_people").await?;
        let ids = vizier_http::api::v1::people::ids(&message.ids);
        serve(people::by_ids(&self.0.svc, &ids)).await
    }
}
