//! The gRPC server: every `vizier.v1` service, `grpc.health.v1` and reflection, over TLS when
//! configured.

use std::future::Future;
use std::net::SocketAddr;
use std::time::Duration;

use tonic::transport::{Identity, Server, ServerTlsConfig};
use tonic_health::ServingStatus;
use vizier_core::config::fleet::{FleetGrpcConfig, GrpcAuth};
use vizier_core::error::VizierError;
use vizier_core::runtime::VizierRuntime;

use crate::services::Api;

/// How often the health service checks that the bus and the storage still answer.
const HEALTH_EVERY: Duration = Duration::from_secs(10);

/// Why a listen address is refused for `auth: none`, if it is.
pub fn refuse_unauthenticated_bind(config: &FleetGrpcConfig, addr: &SocketAddr) -> Option<String> {
    if config.auth != GrpcAuth::None
        || addr.ip().is_loopback()
        || config.allow_unauthenticated_network
    {
        return None;
    }
    Some(format!(
        "fleet.grpc: auth is none, so anyone who can reach {addr} acts as {}; listen on a loopback \
         address, turn auth on, or set allow_unauthenticated_network: true",
        config.act_as.as_deref().unwrap_or("act_as"),
    ))
}

/// Serves every service on `config.listen` until `shutdown` resolves. The future owns what it
/// needs, so it can be spawned; it resolves only if the server cannot start or stops.
pub fn serve_with_shutdown<F>(
    runtime: &VizierRuntime,
    config: FleetGrpcConfig,
    shutdown: F,
) -> impl Future<Output = vizier_core::Result<()>> + Send + 'static
where
    F: Future<Output = ()> + Send + 'static,
{
    let deps = runtime.deps().clone();
    async move {
        let addr: SocketAddr = config
            .listen
            .parse()
            .map_err(|e| VizierError(format!("fleet.grpc.listen '{}': {e}", config.listen)))?;
        if let Some(refusal) = refuse_unauthenticated_bind(&config, &addr) {
            return Err(VizierError(refusal));
        }
        let api = Api::new(deps).map_err(VizierError)?;
        let listener = tokio::net::TcpListener::bind(addr)
            .await
            .map_err(|e| VizierError(format!("fleet.grpc.listen {addr}: {e}")))?;
        serve_listener(api, &config, listener, shutdown).await
    }
}

/// Serves every service on a listener already bound (a test binds port 0 and reads it back).
pub async fn serve_listener<F>(
    api: Api,
    config: &FleetGrpcConfig,
    listener: tokio::net::TcpListener,
    shutdown: F,
) -> vizier_core::Result<()>
where
    F: Future<Output = ()> + Send + 'static,
{
    let addr = listener
        .local_addr()
        .map_err(|e| VizierError(format!("grpc listener: {e}")))?;
    let (reporter, health) = tonic_health::server::health_reporter();
    let reflection = tonic_reflection::server::Builder::configure()
        .register_encoded_file_descriptor_set(crate::convert::FILE_DESCRIPTOR_SET)
        .build_v1()
        .map_err(|e| VizierError(format!("grpc reflection: {e}")))?;

    let mut builder = Server::builder();
    if let Some(tls) = &config.tls {
        let cert = tokio::fs::read(&tls.cert_file)
            .await
            .map_err(|e| VizierError(format!("fleet.grpc.tls.cert_file: {e}")))?;
        let key = tokio::fs::read(&tls.key_file)
            .await
            .map_err(|e| VizierError(format!("fleet.grpc.tls.key_file: {e}")))?;
        builder = builder
            .tls_config(ServerTlsConfig::new().identity(Identity::from_pem(cert, key)))
            .map_err(|e| VizierError(format!("fleet.grpc.tls: {e}")))?;
    }
    let router =
        crate::services::add_all(builder.add_service(health).add_service(reflection), &api);

    // Serving while the bus and the storage answer; a gateway that can reach neither is taken
    // out of a load balancer's rotation rather than failing every call.
    let watched = api.deps.clone();
    let health_task = tokio::spawn(async move {
        loop {
            let status = match reachable(&watched).await {
                true => ServingStatus::Serving,
                false => ServingStatus::NotServing,
            };
            reporter.set_service_status("", status).await;
            tokio::time::sleep(HEALTH_EVERY).await;
        }
    });

    tracing::info!(%addr, tls = config.tls.is_some(), "grpc listening");
    let served = router
        .serve_with_incoming_shutdown(
            tonic::transport::server::TcpIncoming::from(listener),
            shutdown,
        )
        .await
        .map_err(|e| VizierError(format!("grpc: {e}")));
    health_task.abort();
    served
}

async fn reachable(deps: &vizier_core::dependencies::VizierDependencies) -> bool {
    let bus = deps
        .transport
        .bus()
        .state
        .get("cluster.version")
        .await
        .is_ok();
    let storage = vizier_core::storage::user::UserStorage::get_user(deps.storage.as_ref(), "")
        .await
        .is_ok();
    bus && storage
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(auth: GrpcAuth, allow: bool) -> FleetGrpcConfig {
        FleetGrpcConfig {
            auth,
            act_as: Some("admin".into()),
            allow_unauthenticated_network: allow,
            ..Default::default()
        }
    }

    #[test]
    fn auth_none_is_refused_on_an_address_others_can_reach() {
        let open: SocketAddr = "0.0.0.0:50051".parse().unwrap();
        let local: SocketAddr = "127.0.0.1:50051".parse().unwrap();
        let refusal =
            refuse_unauthenticated_bind(&config(GrpcAuth::None, false), &open).expect("refused");
        assert!(refusal.contains("admin"), "{refusal}");
        assert!(refuse_unauthenticated_bind(&config(GrpcAuth::None, false), &local).is_none());
        assert!(refuse_unauthenticated_bind(&config(GrpcAuth::None, true), &open).is_none());
        assert!(refuse_unauthenticated_bind(&config(GrpcAuth::Required, false), &open).is_none());
    }
}
