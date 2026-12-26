#![allow(non_snake_case)]

pub mod catalog;
pub mod project;
pub mod wire;

pub use catalog::{
    COMPILED_THERMO_MATRIX, CompiledThermoTuple, MaterialEvalReport, MaterialSolverMode,
    MaterialThermoConfig, evaluateActiveMaterialAt, fitPoly8FromTable, fitSutherlandFromTable,
    formatOpenFoamMaterialDict, hydrateMaterialFromConstantEntries, isCompiledThermoTuple,
    loadMaterialDiskCache, populateMaterialConfigFromSchema, saveMaterialDiskCache,
    sutherlandFromFluent3Coeff, validEnergiesFor, validEosFor, validThermoTypesForSolver,
    validThermosFor, validTransportsFor,
    BC_DOC_SECTION_PREFIX, BC_DOC_SECTION_SUFFIX, BcLintDiag, ColorPalette,
    ColorPaletteRegistry, ColorSwatch, ConstraintOrigin, DEFAULT_WALL_RGBA, DimensionSet,
    DisplayUnitConverter, FormattedOpenFoamBc, LogDiagnosis, LogDiagnosisEngine,
    SolverConstraintEngine, ValidationIssue, ValidationSeverity, allocateUniquePatchColor,
    autoFactorizeDecomp, deduplicatePatchColors, distinctColor256, expectedPolyMeshPatchType,
    formatOpenFoamBcBlock, formatOpenFoamBcDict, formatOpenFoamScalar, formatPatchAllFieldsDoc,
    inferRoleFromDiskBcs, lintOpenFoamBcDoc, lintOpenFoamFieldBlock, parseOpenFoamFieldBlock, loadBcDiskCache, parseOpenFoamParamValue,
    parseOpenFoamVec3, parsePatchAllFieldsDoc, sanitizeCleanF64, saveBcDiskCache,
    summarizePatchBcCompact, validateSetupInMemory,
};
pub use catalog::physicsCatalog::*;
pub use project::caseArchive::{
    BASE_MESH_WARN_BYTES, CaseScanSummary, CaseSyncFilter, FFCA_MAGIC, FFCA_VERSION,
    RemoteCaseEntry, packCaseArchive, resolveSafeCaseFile, scanCaseDir,
};
pub use project::geomCache::{
    CaseIntegrityState, FFCI_MAGIC, FFCI_VERSION, FFGS_MAGIC, FFGS_VERSION, GeomStateSnapshot,
    computeCaseDictsHash, computeFastPolyMeshHash, xxh3Digest64,
};
pub use project::project::{
    BodyRecord, FFPR_HEADER_SIZE, FFPR_MAGIC, FFPR_VERSION, ProjectCameraState, ProjectError,
    ProjectMetadata, ProjectSolverConfig, ffprFlags,
};
pub use wire::binCodec;
pub use wire::cadRpc::{
    CadBodyMeta, CadCurveMeta, CadHandleFrame, CadImportOptsSpec, CadInterferencePair,
    CadOpCodeSpec, CadOpParamsSpec, CadProbeMeta, CadRpcKindSpec, CadRpcMeta, CadRpcReply,
    CadRpcRequestSpec, LivePhaseSpec, SketchEntityInput, decodeCadRpcResponse, encodeCadRpcRequest,
};
pub use wire::cadm::{
    CADM_HEADER_SIZE, CADM_MAGIC, CADM_VERSION, CadmChunk, CadmError, CadmFlags, CadmHeader,
    GeometryAssociativityTable, SkinMeshBuffers, SkinPatchStats,
};
pub use wire::computeDto::{CaseCreatePayload, RemoteCaseSummary};
pub use wire::computeRpc::{
    CaseCreateSpecDto, CaseDictEditDto, CaseFieldEntryDto, CaseMeshPatchDto, CaseMesherSpecDto,
    CaseMonitorEntryDto, CaseMonitorSeriesDto, CasePatchFieldBcDto, CaseSnapshotDto,
    ComputeRpcKindSpec, ComputeRpcReply, ComputeRpcRequestSpec, PtyClientFrame, PtyServerFrame,
    TelemetryFrame, decodeComputeRpcResponse, decodePtyServerFrame, decodeTelemetryFrame,
    encodeComputeRpcRequest, encodePtyClientFrame,
};
pub use wire::engineRpc::{
    EngineRpcKindSpec, EngineRpcReply, EngineRpcRequestSpec, SectionPlaneRpcSpec, decodeEngineRpcResponse,
    encodeEngineRpcRequest,
};
pub use wire::rpc::{
    ActiveProcessDto, ActiveProcessRankDto, BcParamValue, CadCommand, ComputeCommand, ConnectionMode, ControlDictConfig, DecomposeMethod,
    EngineMeshStats, EngineQualityStats, FaceSignature, FieldBcConfig, FunctionObjectSpec,
    FvOptionSpec, FvSchemesConfig, FvSolutionConfig, HistoryOp, InitMethod, InletMode,
    LinearSolverConfig, LoadedMeshKind, MeshObjectState, MeshPatchRecord, MeshPatchStats,
    MeshSetupConfig, MesherKind, NamedPatchGroup, OpenFoamCapabilities, OpenFoamFlavor,
    OpenFoamInstall, PatchBc, PatchInfo, PatchRole, PhysicsSetupState, SectionPlaneSpec,
    ResidualEntryDto, ServerStatus, SetFieldRegionConfig, SetFieldShape, TelemetrySample, WallMode,
};
pub use wire::{assetsCatalogGenerated, cadRpcGenerated, computeRpcGenerated, engineRpcGenerated, rpc};
pub use project::caseArchive;
