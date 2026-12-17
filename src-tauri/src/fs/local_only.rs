//! FR-FS-08, 13, 15: local-models-only mode for a workspace, and per-grant local-only paths.
use super::messages;
use serde::Serialize;

/// The `dataRoute` of a model route (API-SPEC `local_only_violation`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DataRoute {
    OnDevice,
    Cloud,
}

/// `workspaces.local_only` (DATA-DICTIONARY).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelMode {
    #[default]
    Any,
    LocalOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolReach {
    Local,
    Network,
}

/// FR-FS-08: the routes the model picker may offer.
pub fn selectable_routes(mode: ModelMode, routes: &[DataRoute]) -> Vec<DataRoute> {
    let allowed = |r: &&DataRoute| mode == ModelMode::Any || **r == DataRoute::OnDevice;
    routes.iter().filter(allowed).copied().collect()
}

/// FR-FS-15: network tools are off and cannot be turned on while the mode is on.
pub fn enable_tool(mode: ModelMode, reach: ToolReach) -> Result<(), String> {
    if mode == ModelMode::LocalOnly && reach == ToolReach::Network {
        return Err(messages::NETWORK_TOOL_LOCKED.into());
    }
    Ok(())
}
