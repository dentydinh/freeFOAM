use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DialogId {
    PreImport,
    WslConsole,
}

#[derive(Debug, Default)]
pub struct DialogManager {
    poppedOut: BTreeSet<DialogId>,
    activeModals: BTreeSet<DialogId>,
}

impl DialogManager {
    pub fn setModalOpen(&mut self, id: DialogId, open: bool) {
        if open {
            self.activeModals.insert(id);
        } else {
            self.activeModals.remove(&id);
        }
    }

    pub fn hasModal(&self) -> bool {
        !self.activeModals.is_empty()
    }

    pub fn setPoppedOut(&mut self, id: DialogId, popout: bool) {
        if popout {
            self.poppedOut.insert(id);
        } else {
            self.poppedOut.remove(&id);
        }
    }
}
