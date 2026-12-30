use crate::{
    domain::timeline_import::undo_import,
    model::Snapshot,
    storage::{DirectoryRepository, Preferences, Workspace},
};
use chrono::{DateTime, FixedOffset, Local};

pub trait Clock {
    fn now(&self) -> DateTime<FixedOffset>;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<FixedOffset> {
        Local::now().fixed_offset()
    }
}

pub trait Repository {
    fn save(&self, candidate: &Workspace) -> Result<(), String>;
}

impl Repository for DirectoryRepository {
    fn save(&self, candidate: &Workspace) -> Result<(), String> {
        DirectoryRepository::save(self, candidate)
    }
}

pub enum Command {
    ReplaceSnapshot(Snapshot),
    Import { snapshot: Snapshot, id: String },
    UndoImport(String),
    SetDark(bool),
    SetPreferences(Preferences),
    Save,
    Undo,
}

pub struct AppState {
    workspace: Workspace,
    revision: u64,
    undo: Option<Undo>,
}

enum Undo {
    Snapshot(Snapshot),
    Import(String),
}

enum UndoUpdate {
    Keep,
    Capture,
    Set(Option<Undo>),
}

pub struct PendingWrite {
    expected_revision: u64,
    candidate: Workspace,
    undo: UndoUpdate,
    publishes: bool,
}

pub struct DurableWrite(PendingWrite);

impl PendingWrite {
    pub fn persist(self, repository: &impl Repository) -> Result<DurableWrite, String> {
        repository.save(&self.candidate)?;
        Ok(DurableWrite(self))
    }
}

impl AppState {
    pub fn new(workspace: Workspace) -> Self {
        Self {
            workspace,
            revision: 0,
            undo: None,
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.workspace.snapshot
    }

    pub fn preferences(&self) -> &Preferences {
        &self.workspace.preferences
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn can_undo(&self) -> bool {
        self.undo.is_some()
    }

    pub fn publish_migration(&mut self, workspace: Workspace) {
        self.workspace = workspace;
        self.revision += 1;
        self.undo = None;
    }

    pub fn apply(&mut self, repository: &impl Repository, command: Command) -> Result<(), String> {
        if let Some(write) = self.prepare(command)? {
            self.publish(write.persist(repository)?);
        }
        Ok(())
    }

    pub fn prepare(&self, command: Command) -> Result<Option<PendingWrite>, String> {
        let mut preferences = self.workspace.preferences.clone();
        let mut publishes = true;
        let (snapshot, undo) = match command {
            Command::Save => {
                publishes = false;
                (self.snapshot().clone(), UndoUpdate::Keep)
            }
            Command::ReplaceSnapshot(snapshot) => (snapshot, UndoUpdate::Capture),
            Command::Import { snapshot, id } => (snapshot, UndoUpdate::Set(Some(Undo::Import(id)))),
            Command::UndoImport(id) => {
                let mut snapshot = self.snapshot().clone();
                if !undo_import(&mut snapshot, &id) {
                    return Err("找不到可撤销的导入记录".into());
                }
                (snapshot, UndoUpdate::Set(None))
            }
            Command::SetDark(dark) => {
                if preferences.dark == dark {
                    return Ok(None);
                }
                preferences.dark = dark;
                (self.snapshot().clone(), UndoUpdate::Keep)
            }
            Command::SetPreferences(next) => {
                preferences = next;
                (self.snapshot().clone(), UndoUpdate::Keep)
            }
            Command::Undo => {
                let snapshot = match &self.undo {
                    Some(Undo::Snapshot(snapshot)) => snapshot.clone(),
                    Some(Undo::Import(id)) => {
                        let mut snapshot = self.snapshot().clone();
                        if !undo_import(&mut snapshot, id) {
                            return Err("找不到可撤销的导入记录".into());
                        }
                        snapshot
                    }
                    None => return Ok(None),
                };
                (snapshot, UndoUpdate::Set(None))
            }
        };
        let candidate = Workspace {
            snapshot,
            preferences,
            migration: self.workspace.migration.clone(),
            extra: self.workspace.extra.clone(),
        };
        Ok(Some(PendingWrite {
            expected_revision: self.revision,
            candidate,
            undo,
            publishes,
        }))
    }

    pub fn publish(&mut self, write: DurableWrite) {
        let PendingWrite {
            expected_revision,
            candidate,
            undo,
            publishes,
        } = write.0;
        assert_eq!(
            self.revision, expected_revision,
            "durable writes must be serialized"
        );
        if publishes {
            let before = std::mem::replace(&mut self.workspace, candidate);
            match undo {
                UndoUpdate::Keep => {}
                UndoUpdate::Capture => self.undo = Some(Undo::Snapshot(before.snapshot)),
                UndoUpdate::Set(undo) => self.undo = undo,
            }
            self.revision += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct TestRepository {
        saved: RefCell<Option<Workspace>>,
        fail: bool,
    }

    impl Repository for TestRepository {
        fn save(&self, candidate: &Workspace) -> Result<(), String> {
            if self.fail {
                return Err("injected write failure".into());
            }
            self.saved.replace(Some(candidate.clone()));
            Ok(())
        }
    }

    #[test]
    fn write_failure_keeps_snapshot_revision_and_undo() {
        let mut state = AppState::new(Workspace::default());
        let mut next = Snapshot::default();
        next.extra.insert("unknown".into(), true.into());
        let mut repository = TestRepository {
            fail: true,
            ..TestRepository::default()
        };
        assert!(
            state
                .apply(&repository, Command::ReplaceSnapshot(next.clone()))
                .is_err()
        );
        assert_eq!(state.revision(), 0);
        assert!(state.snapshot().extra.is_empty());
        assert!(!state.can_undo());

        repository.fail = false;
        state
            .apply(&repository, Command::ReplaceSnapshot(next))
            .unwrap();
        state.apply(&repository, Command::SetDark(true)).unwrap();
        repository.fail = true;
        assert!(state.apply(&repository, Command::Undo).is_err());
        assert_eq!(state.revision(), 2);
        assert!(state.can_undo());

        repository.fail = false;
        state.apply(&repository, Command::Undo).unwrap();
        assert_eq!(state.revision(), 3);
        assert!(state.snapshot().extra.is_empty());
        assert!(!state.can_undo());
        assert!(repository.saved.borrow().as_ref().unwrap().preferences.dark);
    }
}
