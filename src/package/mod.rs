//! Package management for Fajar Lang projects.
//!
//! Handles `fj.toml` project manifests, project scaffolding (`fj new`),
//! and project builds (`fj build`).

pub mod audit;
pub mod client;
pub mod manifest;
pub mod registry;
pub mod registry_cli;
pub mod registry_db;
pub mod sbom;
pub mod server;
pub mod v12;

pub use manifest::{ProjectConfig, find_project_root};
pub use registry::{Registry, SemVer, VersionConstraint};

// Re-export deployment utilities (containers, observability, runtime mgmt, security).
pub use crate::deployment;

/// Returns the list of deployment subsystem names.
pub fn deployment_subsystems() -> Vec<&'static str> {
    vec!["containers", "observability", "runtime_mgmt", "security"]
}

/// Returns the list of package v2 feature names.
pub fn package_v2_features() -> Vec<&'static str> {
    vec![
        "workspaces",
        "build_scripts",
        "conditional",
        "cross_compile",
    ]
}
