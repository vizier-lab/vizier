//! Vizier's gRPC API.
//!
//! One rpc per REST operation, its messages generated from the OpenAPI document, each handler
//! calling the same `vizier_core::service` function as its REST handler. Nothing is served yet:
//! this crate is the skeleton the proto, the server and the services are added to.
