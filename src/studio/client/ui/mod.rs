pub mod chrome;
pub mod dialogs;
pub mod panels;
pub mod wslConsole;

pub use chrome::{bottomDock, titlebar, toolCommands, toolPalette};
pub use dialogs::{
    bcPopup, graphicsPopup, importDialog, materialPopup, meshPopup, newCaseWizard, remoteSyncDialog, screenCapture,
    settings,
};
pub use freeFOAMUiKit::{fonts, i18n, svgIcons, theme, uiKit};
pub use panels::{bcBadges, cadToolHud, caseBrowser, inspector, schemaForm, tree, viewportHud};
