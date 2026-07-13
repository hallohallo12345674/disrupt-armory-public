use std::fs;
use std::path::{Path, PathBuf};

use tauri::Manager;

use crate::models::AppSettings;

const SETTINGS_FILE_NAME: &str = "app_settings.json";
pub const DEFAULT_PACK_OUTPUT_DIR_NAME: &str = "Packed";

pub fn load_app_settings(app: &tauri::AppHandle) -> Result<AppSettings, String> {
    let path = settings_file_path(app)?;
    if !path.exists() {
        return Ok(AppSettings::default());
    }

    let source = fs::read_to_string(&path)
        .map_err(|err| format!("failed to read app settings {}: {err}", path.display()))?;
    serde_json::from_str(&source)
        .map_err(|err| format!("failed to parse app settings {}: {err}", path.display()))
}

pub fn save_app_settings(app: &tauri::AppHandle, settings: &AppSettings) -> Result<(), String> {
    let path = settings_file_path(app)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            format!(
                "failed to create app settings directory {}: {err}",
                parent.display()
            )
        })?;
    }

    let serialized = serde_json::to_string_pretty(settings)
        .map_err(|err| format!("failed to serialize app settings: {err}"))?;
    fs::write(&path, serialized)
        .map_err(|err| format!("failed to write app settings {}: {err}", path.display()))
}

pub fn resolve_packing_tool_path(settings: &AppSettings) -> Result<PathBuf, String> {
    let raw_path = settings
        .gibbed_packing_tool_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "No external packing tool configured. Set the path to Gibbed.Disrupt.ConvertBinaryObject.exe in Settings.".to_string()
        })?;

    let path = PathBuf::from(raw_path);
    if !path.is_file() {
        return Err(format!(
            "The configured packing tool was not found: {}",
            path.display()
        ));
    }

    Ok(path)
}

pub fn resolve_entity_library_pack_tool_path(settings: &AppSettings) -> Result<PathBuf, String> {
    let raw_path = settings
        .entity_library_pack_tool_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "Entity Library pack tool is missing in app settings.".to_string()
        })?;

    let path = PathBuf::from(raw_path);
    if !path.is_file() {
        return Err(format!(
            "The configured Entity Library pack tool was not found: {}",
            path.display()
        ));
    }

    Ok(path)
}

pub fn resolve_item_originals_root(settings: &AppSettings) -> Result<PathBuf, String> {
    let raw_path = settings
        .item_originals_root
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "Item Original Game Folder is missing in app settings.".to_string()
        })?;

    let path = PathBuf::from(raw_path);
    if !path.is_dir() {
        return Err(format!(
            "The configured item original folder was not found or is not a directory: {}",
            path.display()
        ));
    }

    Ok(path)
}

pub fn resolve_depload_pack_tool_path(settings: &AppSettings) -> Result<PathBuf, String> {
    let raw_path = settings
        .depload_pack_tool_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Depload pack tool is missing in app settings.".to_string())?;

    let path = PathBuf::from(raw_path);
    if !path.is_file() {
        return Err(format!(
            "The configured Depload pack tool was not found: {}",
            path.display()
        ));
    }

    Ok(path)
}

pub fn resolve_localization_original_file(settings: &AppSettings) -> Result<PathBuf, String> {
    let raw_path = settings
        .localization_original_file
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Localization Original File is missing in app settings.".to_string())?;

    let path = PathBuf::from(raw_path);
    if !path.is_file() {
        return Err(format!(
            "The configured localization original file was not found: {}",
            path.display()
        ));
    }

    Ok(path)
}

pub fn resolve_localization_pack_tool_path(settings: &AppSettings) -> Result<PathBuf, String> {
    let raw_path = settings
        .localization_pack_tool_path
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Localization pack tool is missing in app settings.".to_string())?;

    let path = PathBuf::from(raw_path);
    if !path.is_file() {
        return Err(format!(
            "The configured localization pack tool was not found: {}",
            path.display()
        ));
    }

    Ok(path)
}

pub fn resolve_pack_output_folder(
    workspace_root: &Path,
    settings: &AppSettings,
) -> Result<PathBuf, String> {
    let folder = if let Some(custom) = settings
        .custom_pack_output_folder
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        PathBuf::from(custom)
    } else {
        workspace_root.join(DEFAULT_PACK_OUTPUT_DIR_NAME)
    };

    fs::create_dir_all(&folder).map_err(|err| {
        format!(
            "Could not create output folder: {} ({err})",
            folder.display()
        )
    })?;

    if !folder.is_dir() {
        return Err(format!(
            "Output folder is not a directory: {}",
            folder.display()
        ));
    }

    Ok(folder)
}

fn settings_file_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map_err(|err| format!("failed to resolve app config directory: {err}"))
        .map(|dir| dir.join(SETTINGS_FILE_NAME))
}

#[cfg(test)]
mod tests {
    use super::{
        resolve_depload_pack_tool_path, resolve_entity_library_pack_tool_path,
        resolve_item_originals_root, resolve_localization_pack_tool_path,
        resolve_pack_output_folder, resolve_packing_tool_path, DEFAULT_PACK_OUTPUT_DIR_NAME,
    };
    use crate::models::AppSettings;
    use std::fs;
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn rejects_missing_packing_tool_path() {
        let error = resolve_packing_tool_path(&AppSettings::default()).expect_err("missing path");

        assert!(error.contains("Settings"));
    }

    #[test]
    fn rejects_nonexistent_packing_tool_path() {
        let settings = AppSettings {
            gibbed_packing_tool_path: Some(
                "E:/missing/Gibbed.Disrupt.ConvertBinaryObject.exe".to_string(),
            ),
            ..AppSettings::default()
        };

        let error = resolve_packing_tool_path(&settings).expect_err("missing file");

        assert!(error.contains("not found"));
    }

    #[test]
    fn accepts_existing_packing_tool_path() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("packing-tool-{}-{unique}.exe", std::process::id()));
        fs::write(&path, "stub").expect("write stub tool");

        let settings = AppSettings {
            gibbed_packing_tool_path: Some(path.to_string_lossy().to_string()),
            ..AppSettings::default()
        };

        let resolved = resolve_packing_tool_path(&settings).expect("resolve tool path");

        assert_eq!(resolved, path);
    }

    #[test]
    fn rejects_missing_entity_library_pack_tool_path() {
        let error =
            resolve_entity_library_pack_tool_path(&AppSettings::default()).expect_err("missing");

        assert!(error.contains("Entity Library pack tool"));
    }

    #[test]
    fn rejects_missing_item_originals_root() {
        let error = resolve_item_originals_root(&AppSettings::default()).expect_err("missing");

        assert!(error.contains("Item Original Game Folder"));
    }

    #[test]
    fn rejects_nonexistent_item_originals_root() {
        let settings = AppSettings {
            item_originals_root: Some("E:/missing/item-originals".to_string()),
            ..AppSettings::default()
        };

        let error = resolve_item_originals_root(&settings).expect_err("missing dir");

        assert!(error.contains("not found"));
    }

    #[test]
    fn accepts_existing_item_originals_root() {
        let dir = test_dir("item-originals-root");
        fs::create_dir_all(&dir).expect("create dir");

        let settings = AppSettings {
            item_originals_root: Some(dir.to_string_lossy().to_string()),
            ..AppSettings::default()
        };

        let resolved = resolve_item_originals_root(&settings).expect("resolve originals root");

        assert_eq!(resolved, dir);
    }

    #[test]
    fn rejects_missing_depload_pack_tool_path() {
        let error = resolve_depload_pack_tool_path(&AppSettings::default()).expect_err("missing");

        assert!(error.contains("Depload pack tool"));
    }

    #[test]
    fn accepts_existing_entity_library_pack_tool_path() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "entity-pack-tool-{}-{unique}.exe",
            std::process::id()
        ));
        fs::write(&path, "stub").expect("write stub tool");

        let settings = AppSettings {
            entity_library_pack_tool_path: Some(path.to_string_lossy().to_string()),
            ..AppSettings::default()
        };

        let resolved =
            resolve_entity_library_pack_tool_path(&settings).expect("resolve entity tool path");

        assert_eq!(resolved, path);
    }

    #[test]
    fn rejects_missing_localization_pack_tool_path() {
        let error =
            resolve_localization_pack_tool_path(&AppSettings::default()).expect_err("missing path");

        assert!(error.contains("Localization pack tool"));
    }

    #[test]
    fn accepts_existing_localization_pack_tool_path() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "loc-pack-tool-{}-{unique}.exe",
            std::process::id()
        ));
        fs::write(&path, "stub").expect("write stub tool");

        let settings = AppSettings {
            localization_pack_tool_path: Some(path.to_string_lossy().to_string()),
            ..AppSettings::default()
        };

        let resolved =
            resolve_localization_pack_tool_path(&settings).expect("resolve loc tool path");

        assert_eq!(resolved, path);
    }

    #[test]
    fn uses_workspace_packed_folder_by_default() {
        let workspace = test_dir("default-output");
        fs::create_dir_all(&workspace).expect("create workspace");

        let folder =
            resolve_pack_output_folder(&workspace, &AppSettings::default()).expect("resolve");

        assert_eq!(folder, workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME));
        assert!(folder.is_dir());
    }

    #[test]
    fn uses_custom_output_folder_when_configured() {
        let workspace = test_dir("custom-output-workspace");
        let custom = test_dir("custom-output-target");
        fs::create_dir_all(&workspace).expect("create workspace");
        let settings = AppSettings {
            custom_pack_output_folder: Some(custom.to_string_lossy().to_string()),
            ..AppSettings::default()
        };

        let folder = resolve_pack_output_folder(&workspace, &settings).expect("resolve");

        assert_eq!(folder, custom);
        assert!(folder.is_dir());
    }

    #[test]
    fn creates_missing_default_output_folder() {
        let workspace = test_dir("create-packed");
        fs::create_dir_all(&workspace).expect("create workspace");
        let packed = workspace.join(DEFAULT_PACK_OUTPUT_DIR_NAME);
        assert!(!packed.exists());

        let folder =
            resolve_pack_output_folder(&workspace, &AppSettings::default()).expect("resolve");

        assert_eq!(folder, packed);
        assert!(packed.is_dir());
    }

    fn test_dir(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time")
            .as_nanos();
        std::env::current_dir()
            .expect("current dir")
            .join("target")
            .join("settings-tests")
            .join(format!("{label}-{}-{unique}", std::process::id()))
    }
}
