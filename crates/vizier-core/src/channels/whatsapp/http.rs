//! The library's HTTP client over reqwest, which vizier already links, in place of the
//! library's own (a second TLS stack).

use std::time::Duration;

use async_trait::async_trait;
use wacore::net::{HttpClient, HttpRequest, HttpResponse};
use whatsapp_rust::anyhow;

/// Media is the largest thing fetched or sent.
const TIMEOUT: Duration = Duration::from_secs(120);

pub struct ReqwestHttp(pub reqwest::Client);

#[async_trait]
impl HttpClient for ReqwestHttp {
    async fn execute(&self, request: HttpRequest) -> anyhow::Result<HttpResponse> {
        let method = reqwest::Method::from_bytes(request.method.as_bytes())?;
        let mut builder = self.0.request(method, &request.url).timeout(TIMEOUT);
        for (name, value) in &request.headers {
            builder = builder.header(name, value);
        }
        if let Some(body) = request.body {
            builder = builder.body(body);
        }
        // A non-2xx is a response, not an error: the library reads the status.
        let response = builder.send().await.map_err(reqwest::Error::without_url)?;
        let status_code = response.status().as_u16();
        let body = response
            .bytes()
            .await
            .map_err(reqwest::Error::without_url)?
            .to_vec();
        Ok(HttpResponse { status_code, body })
    }
}
