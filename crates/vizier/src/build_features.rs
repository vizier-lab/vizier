//! The binary's own Cargo flags, reported with the engine's through `vizier_core::build`, which
//! cannot see this crate's `cfg`.

/// Tell the engine which of its `HOST_FEATURES` this binary was built with.
pub fn register() {
    vizier_core::build::register_host(vec![
        #[cfg(feature = "role-gateway-http")]
        "role-gateway-http",
        #[cfg(feature = "role-gateway-grpc")]
        "role-gateway-grpc",
        #[cfg(feature = "role-worker")]
        "role-worker",
        #[cfg(feature = "role-channels")]
        "role-channels",
        #[cfg(feature = "role-control")]
        "role-control",
        #[cfg(feature = "role-bus")]
        "role-bus",
        #[cfg(feature = "gateway-grpc")]
        "gateway-grpc",
        #[cfg(feature = "bus-nats")]
        "bus-nats",
        #[cfg(feature = "bus-vizier")]
        "bus-vizier",
    ]);
}

#[cfg(test)]
mod tests {
    /// The default build has every host flag, so each row of the engine's table must be named above.
    #[cfg(all(feature = "role-all", feature = "bus-nats", feature = "bus-vizier", feature = "gateway-grpc"))]
    #[test]
    fn the_default_build_reports_every_host_flag() {
        super::register();
        let rows = vizier_core::build::rows();
        for host in vizier_core::build::HOST_FEATURES {
            assert!(rows.iter().any(|r| r.flag == host.flag && r.enabled), "{} is registered", host.flag);
        }
    }
}
