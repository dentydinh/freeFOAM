pub mod colorPalette;
pub mod openFOAMBcFormat;
pub mod openFOAMMaterialFormat;
pub mod physicsCatalog;
pub mod solveRules;
pub mod units;
pub mod validation;

pub use colorPalette::{
    ColorPalette, ColorPaletteRegistry, ColorSwatch, DEFAULT_WALL_RGBA, allocateUniquePatchColor,
    deduplicatePatchColors, distinctColor256,
};
pub use openFOAMBcFormat::{
    BC_DOC_SECTION_PREFIX, BC_DOC_SECTION_SUFFIX, BcLintDiag, FormattedOpenFoamBc,
    expectedPolyMeshPatchType, formatOpenFoamBcBlock, formatOpenFoamBcDict, formatOpenFoamScalar,
    formatPatchAllFieldsDoc, inferRoleFromDiskBcs, lintOpenFoamBcDoc, lintOpenFoamFieldBlock, parseOpenFoamFieldBlock, loadBcDiskCache,
    parseOpenFoamParamValue, parseOpenFoamVec3, parsePatchAllFieldsDoc, sanitizeCleanF64,
    saveBcDiskCache, summarizePatchBcCompact,
};
pub use openFOAMMaterialFormat::{
    COMPILED_THERMO_MATRIX, CompiledThermoTuple, MaterialEvalReport, MaterialSolverMode,
    MaterialThermoConfig, evaluateActiveMaterialAt, fitPoly8FromTable, fitSutherlandFromTable,
    formatOpenFoamMaterialDict, hydrateMaterialFromConstantEntries, isCompiledThermoTuple,
    loadMaterialDiskCache, populateMaterialConfigFromSchema, saveMaterialDiskCache,
    sutherlandFromFluent3Coeff, validEnergiesFor, validEosFor, validThermoTypesForSolver,
    validThermosFor, validTransportsFor,
};
pub use solveRules::{ConstraintOrigin, SolverConstraintEngine, autoFactorizeDecomp};
pub use units::{DimensionSet, DisplayUnitConverter};
pub use validation::{
    LogDiagnosis, LogDiagnosisEngine, ValidationIssue, ValidationSeverity,
    validateSetupInMemory,
};
