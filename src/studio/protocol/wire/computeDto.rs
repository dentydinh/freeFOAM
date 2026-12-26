use crate::rpc::{NamedPatchGroup, PhysicsSetupState};

#[derive(Debug, Clone)]
pub struct CaseCreatePayload {
    pub caseName: String,
    pub parentDir: Option<String>,
    pub mode: String,
    pub tutorialRelPath: Option<String>,
    pub distro: Option<String>,
    pub setup: PhysicsSetupState,
    pub groups: Vec<NamedPatchGroup>,
}

#[derive(Debug, Clone)]
pub struct RemoteCaseSummary {
    pub name: String,
    pub path: String,
    pub hasControlDict: bool,
    pub hasPolyMesh: bool,
}
