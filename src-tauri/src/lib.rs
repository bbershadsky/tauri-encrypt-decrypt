// Learn more about Tauri commands at https://tauri.app/develop/calling-rust/

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

#[derive(Debug, Serialize, Deserialize)]
pub struct SplitResult {
    pub output_dir: String,
    pub key_path: String,
    pub chunk_count: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SplitOptions {
    pub chunk_size_mb: Option<u32>,
}

fn splitter_binary() -> Option<PathBuf> {
    static CACHE: OnceLock<Option<PathBuf>> = OnceLock::new();
    CACHE.get_or_init(|| {
        // 1. Same directory as current executable (dev: target/debug/splitter.exe)
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                let name = if cfg!(windows) { "splitter.exe" } else { "splitter" };
                let candidate = parent.join(name);
                if candidate.exists() {
                    return Some(candidate);
                }
            }
        }
        // 2. Project layout: src-tauri/../splitter/target/splitter[.exe] or ../splitter.exe
        if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
            let manifest_path = PathBuf::from(&manifest_dir);
            let project_root = manifest_path.parent().unwrap_or(&manifest_path);
            let name = if cfg!(windows) { "splitter.exe" } else { "splitter" };
            let candidate = project_root.join("splitter").join("target").join(name);
            if candidate.exists() {
                return Some(candidate);
            }
            let candidate_root = project_root.join(name);
            if candidate_root.exists() {
                return Some(candidate_root);
            }
        }
        // 3. Use "splitter" / "splitter.exe" - Command will search PATH
        Some(PathBuf::from(if cfg!(windows) { "splitter.exe" } else { "splitter" }))
    })
    .clone()
}

fn run_splitter(
    file_path: &Path,
    output_dir: Option<&Path>,
    key_path: &Path,
    chunk_size_mb: u32,
) -> Result<SplitResult, String> {
    let bin = splitter_binary().ok_or("splitter binary not found")?;

    let file_path_str = file_path
        .to_str()
        .ok_or("Invalid file path")?;
    let key_path_str = key_path.to_str().ok_or("Invalid key path")?;

    let mut cmd = Command::new(&bin);
    cmd.arg("-op").arg("split");
    cmd.arg("-file").arg(file_path_str);
    cmd.arg("-e");
    cmd.arg("-size").arg(chunk_size_mb.to_string());
    cmd.arg("-format").arg("MB");
    cmd.arg("-key-path").arg(key_path_str);
    cmd.arg("-save-key");
    cmd.arg("-v");

    if let Some(out) = output_dir {
        if let Some(s) = out.to_str() {
            cmd.arg("-out").arg(s);
        }
    }

    // Run from directory of input file so relative paths work
    if let Some(parent) = file_path.parent() {
        cmd.current_dir(parent);
    }

    let output = cmd.output().map_err(|e| format!("Failed to run splitter: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Splitter failed: {}", stderr.trim()));
    }

    // Output dir: splitter creates "file-data_<filename>" in output dir (or cwd)
    let file_name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let out_dir = output_dir.unwrap_or_else(|| file_path.parent().unwrap_or(Path::new(".")));
    let chunk_dir_name = format!("file-data_{}", file_name);
    let output_dir_path = out_dir.join(&chunk_dir_name);

    if !output_dir_path.exists() {
        return Err(format!(
            "Expected output directory not found: {}",
            output_dir_path.display()
        ));
    }

    // Count chunks (data_* files)
    let chunk_count = std::fs::read_dir(&output_dir_path)
        .map_err(|e| e.to_string())?
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.file_name()
                .to_str()
                .map(|s| s.starts_with("data_"))
                .unwrap_or(false)
        })
        .count() as u64;

    Ok(SplitResult {
        output_dir: output_dir_path.to_string_lossy().into_owned(),
        key_path: key_path_str.to_string(),
        chunk_count,
    })
}

#[tauri::command]
fn split_and_encrypt(
    file_path: String,
    options: Option<SplitOptions>,
) -> Result<SplitResult, String> {
    let path = PathBuf::from(&file_path);
    if !path.exists() {
        return Err(format!("File not found: {}", file_path));
    }
    if !path.is_file() {
        return Err("Path is not a file".to_string());
    }

    let chunk_size_mb = options
        .and_then(|o| o.chunk_size_mb)
        .unwrap_or(10)
        .max(1);

    let key_path = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("encryption-key-{}.txt", path.file_name().unwrap_or_default().to_string_lossy()));

    run_splitter(&path, None, &key_path, chunk_size_mb)
}

#[tauri::command]
fn split_and_encrypt_from_bytes(
    file_base64: String,
    filename: String,
    options: Option<SplitOptions>,
) -> Result<SplitResult, String> {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD
        .decode(file_base64.trim())
        .map_err(|e| format!("Invalid base64: {}", e))?;

    let chunk_size_mb = options
        .and_then(|o| o.chunk_size_mb)
        .unwrap_or(10)
        .max(1);

    // Use a persistent dir in system temp (we don't delete it so returned paths stay valid)
    let temp_base = std::env::temp_dir().join(format!(
        "tauri-split-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis()
    ));
    std::fs::create_dir_all(&temp_base).map_err(|e| e.to_string())?;
    let temp_file = temp_base.join(&filename);
    std::fs::write(&temp_file, &data).map_err(|e| e.to_string())?;

    let key_path = temp_base.join("encryption-key.txt");

    run_splitter(&temp_file, Some(&temp_base), &key_path, chunk_size_mb)
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MergeResult {
    pub output_file: String,
}

#[derive(Debug, Deserialize)]
struct MergeArgs {
    #[serde(rename = "chunkDirPath")]
    chunk_dir_path: String,
    #[serde(rename = "keyPath")]
    key_path: String,
}

#[tauri::command]
fn merge_and_decrypt(args: MergeArgs) -> Result<MergeResult, String> {
    let chunk_dir = PathBuf::from(&args.chunk_dir_path);
    let key_path_buf = PathBuf::from(&args.key_path);

    if !chunk_dir.exists() {
        return Err(format!("Chunk directory not found: {}", args.chunk_dir_path));
    }
    if !chunk_dir.is_dir() {
        return Err("Chunk path is not a directory".to_string());
    }
    if !key_path_buf.exists() {
        return Err(format!("Key file not found: {}", args.key_path));
    }
    if !key_path_buf.is_file() {
        return Err("Key path is not a file".to_string());
    }

    let bin = splitter_binary().ok_or("splitter binary not found")?;
    let chunk_dir_str = chunk_dir
        .to_str()
        .ok_or("Invalid chunk directory path")?;
    let key_path_str = key_path_buf.to_str().ok_or("Invalid key path")?;

    let mut cmd = Command::new(&bin);
    cmd.arg("-op").arg("merge");
    cmd.arg("-file").arg(chunk_dir_str);
    cmd.arg("-e");
    cmd.arg("-key").arg(key_path_str);
    cmd.arg("-v");

    // Merge writes output to cwd; use parent of chunk dir so file appears next to the folder
    if let Some(parent) = chunk_dir.parent() {
        cmd.current_dir(parent);
    }

    let output = cmd.output().map_err(|e| format!("Failed to run splitter: {}", e))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Merge failed: {}", stderr.trim()));
    }

    // Output filename: splitter uses directory name without "file-data_" prefix
    let dir_name = chunk_dir
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("merged");
    let output_file_name = dir_name.strip_prefix("file-data_").unwrap_or(dir_name);
    let output_file = chunk_dir
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(output_file_name);

    if !output_file.exists() {
        return Err(format!(
            "Expected output file not found: {}",
            output_file.display()
        ));
    }

    Ok(MergeResult {
        output_file: output_file.to_string_lossy().into_owned(),
    })
}

#[tauri::command]
fn greet(name: &str) -> String {
    format!("Hello, {}! You've been greeted from Rust!", name)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .invoke_handler(tauri::generate_handler![
            greet,
            split_and_encrypt,
            split_and_encrypt_from_bytes,
            merge_and_decrypt
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
