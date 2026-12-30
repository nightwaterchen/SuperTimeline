use crate::domain::rest_day::{RestDaySettings, RestDayYearData};
use crate::model::Snapshot;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

mod compat;
mod legacy_import;
mod migration;

pub use compat::MigrationRepair;
pub use legacy_import::{LegacyImportCounts, append_legacy_import, decode_legacy_import};
pub use migration::{MigrationCounts, MigrationPreview};

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    #[serde(deserialize_with = "decode_snapshot")]
    pub snapshot: Snapshot,
    pub preferences: Preferences,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub migration: Option<MigrationRecord>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl Workspace {
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
            .map_err(|error| error.to_string())
    }
}

fn decode_snapshot<'de, D: serde::Deserializer<'de>>(decoder: D) -> Result<Snapshot, D::Error> {
    let value = Value::deserialize(decoder)?;
    Snapshot::decode(&value.to_string()).map_err(serde::de::Error::custom)
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub dark: bool,
    pub background_index: u8,
    pub rest_day_settings: RestDaySettings,
    pub holiday_cache: BTreeMap<String, RestDayYearData>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationRecord {
    pub source: PathBuf,
    pub backup: PathBuf,
}

pub struct DirectoryRepository {
    path: PathBuf,
    _directory_lock: File,
    write_gate: Mutex<()>,
}

impl DirectoryRepository {
    pub fn open(root: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&root)
            .map_err(|error| format!("无法创建数据目录 {}：{error}", root.display()))?;
        let root = root
            .canonicalize()
            .map_err(|error| format!("无法定位数据目录 {}：{error}", root.display()))?;
        let lock_path = root.join("workspace.lock");
        let directory_lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|error| format!("无法打开数据锁 {}：{error}", lock_path.display()))?;
        directory_lock.try_lock().map_err(|error| {
            format!(
                "无法锁定数据目录 {}。若已打开另一个超级时间线窗口，请先关闭它。{error:?}",
                root.display()
            )
        })?;
        Ok(Self {
            path: root.join("workspace.json"),
            _directory_lock: directory_lock,
            write_gate: Mutex::new(()),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<Option<Workspace>, String> {
        Self::read_snapshot(&self.path)
    }

    /// Read a detached snapshot without creating a repository, directory or lock file.
    pub fn read_snapshot(path: &Path) -> Result<Option<Workspace>, String> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("无法读取 {}：{error}", path.display())),
        };
        Workspace::decode(&bytes).map(Some).map_err(|error| {
            format!(
                "数据无法解析。请保留 {}，用有效备份恢复后再启动：{error}",
                path.display()
            )
        })
    }

    pub fn save(&self, workspace: &Workspace) -> Result<(), String> {
        let _write = self.write_gate.lock().map_err(|_| "数据仓库写入线程异常")?;
        self.save_locked(workspace, replace_file)
    }

    fn save_locked(
        &self,
        workspace: &Workspace,
        replace: impl FnOnce(&Path, &Path) -> io::Result<()>,
    ) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(workspace)
            .map_err(|error| format!("无法编码数据：{error}"))?;
        write_and_replace(&self.path, &bytes, replace)
            .map_err(|error| format!("无法保存 {}：{error}", self.path.display()))
    }
}

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

pub(crate) fn save_sidecar(path: &Path, data: &[u8]) -> io::Result<()> {
    write_and_replace(path, data, replace_file)
}

fn write_and_replace(
    path: &Path,
    bytes: &[u8],
    replace: impl FnOnce(&Path, &Path) -> io::Result<()>,
) -> io::Result<()> {
    let (temp, mut file) = loop {
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_extension(format!("pending-{}-{sequence}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => break (temp, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| replace(&temp, path));
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

#[cfg(windows)]
fn replace_file(source: &Path, target: &Path) -> io::Result<()> {
    const MOVEFILE_REPLACE_EXISTING: u32 = 1;
    move_windows(source, target, MOVEFILE_REPLACE_EXISTING)
}

#[cfg(windows)]
fn install_new_file(source: &Path, target: &Path) -> io::Result<()> {
    move_windows(source, target, 0)
}

#[cfg(windows)]
fn move_windows(source: &Path, target: &Path, flags: u32) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;

    const MOVEFILE_WRITE_THROUGH: u32 = 8;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn MoveFileExW(existing: *const u16, new: *const u16, flags: u32) -> i32;
    }

    let source = source
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    let target = target
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect::<Vec<_>>();
    // Both paths are NUL-terminated and live through the call. The temporary
    // file shares the target's directory, so the move stays on one volume.
    let result = unsafe {
        MoveFileExW(
            source.as_ptr(),
            target.as_ptr(),
            flags | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn replace_file(source: &Path, target: &Path) -> io::Result<()> {
    fs::rename(source, target)
}

#[cfg(not(windows))]
fn install_new_file(source: &Path, target: &Path) -> io::Result<()> {
    fs::hard_link(source, target)?;
    let _ = fs::remove_file(source);
    Ok(())
}

#[cfg(test)]
mod tests;
