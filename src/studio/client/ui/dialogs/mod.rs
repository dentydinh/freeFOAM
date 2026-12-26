pub mod bcPopup;
pub mod dialogManager;
pub mod graphicsPopup;
pub mod importDialog;
pub mod materialPopup;
pub mod meshPopup;
pub mod newCaseWizard;
pub mod remoteSyncDialog;
pub mod screenCapture;
pub mod settings;

pub use dialogManager::{DialogId, DialogManager};
pub use freeFOAMUiKit::dialogShell::{
    self, DialogFooterAction, DialogOutcome, DialogShell, DialogShellConfig,
};
