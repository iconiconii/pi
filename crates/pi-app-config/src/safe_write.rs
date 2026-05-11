use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::AppConfigError;

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

pub(crate) fn write_json_file(path: &Path, value: &Value) -> Result<(), AppConfigError> {
    let mut bytes =
        serde_json::to_vec_pretty(value).map_err(AppConfigError::SerializeConfigJson)?;
    bytes.push(b'\n');

    if let Some(parent) = parent_directory(path) {
        let parent_existed = parent.exists();
        fs::create_dir_all(parent).map_err(|source| AppConfigError::CreateConfigDirectory {
            path: parent.to_owned(),
            source,
        })?;
        if !parent_existed {
            set_directory_permissions(parent);
        }
    }

    let (mut file, temp_path) = create_temp_file(path)?;
    let write_result = file
        .write_all(&bytes)
        .and_then(|()| file.sync_all())
        .map_err(|source| AppConfigError::WriteConfigFile {
            path: temp_path.clone(),
            source,
        });

    if let Err(err) = write_result {
        let _ = fs::remove_file(&temp_path);
        return Err(err);
    }

    drop(file);
    set_file_permissions(&temp_path);

    if let Err(source) = fs::rename(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(AppConfigError::RenameConfigFile {
            from: temp_path,
            to: path.to_owned(),
            source,
        });
    }

    set_file_permissions(path);
    sync_parent_directory(path);
    Ok(())
}

fn create_temp_file(path: &Path) -> Result<(File, PathBuf), AppConfigError> {
    for attempt in 0..100 {
        let temp_path = temp_path_for(path, attempt);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        set_open_options_mode(&mut options);

        match options.open(&temp_path) {
            Ok(file) => return Ok((file, temp_path)),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(source) => {
                return Err(AppConfigError::WriteConfigFile {
                    path: temp_path,
                    source,
                });
            }
        }
    }

    Err(AppConfigError::WriteConfigFile {
        path: path.to_owned(),
        source: io::Error::new(
            io::ErrorKind::AlreadyExists,
            "failed to create unique temporary file",
        ),
    })
}

fn temp_path_for(path: &Path, attempt: u32) -> PathBuf {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty());
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let temp_name = format!(
        ".pi-config-write.{}.{}.{}.tmp",
        std::process::id(),
        timestamp,
        attempt
    );

    match parent {
        Some(parent) => parent.join(temp_name),
        None => PathBuf::from(temp_name),
    }
}

fn parent_directory(path: &Path) -> Option<&Path> {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
}

fn sync_parent_directory(path: &Path) {
    if let Some(parent) = parent_directory(path) {
        let _ = File::open(parent).and_then(|directory| directory.sync_all());
    }
}

#[cfg(unix)]
fn set_open_options_mode(options: &mut OpenOptions) {
    options.mode(0o600);
}

#[cfg(not(unix))]
fn set_open_options_mode(_options: &mut OpenOptions) {}

#[cfg(unix)]
fn set_directory_permissions(path: &Path) {
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn set_directory_permissions(_path: &Path) {}

#[cfg(unix)]
fn set_file_permissions(path: &Path) {
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn set_file_permissions(_path: &Path) {}
