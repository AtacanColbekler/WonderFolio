//! Manage the native llama.cpp runtime and Qwen scene model on demand.
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use crate::{diagnostics, local_ai, reading_store};

const RELEASE: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b13710";
const MODEL: &str = "qwen2.5-1.5b-instruct-q4_k_m.gguf";
const MODEL_URL: &str = "https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf";
const MODEL_SHA: &str = "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e";

fn asset() -> Result<(&'static str, &'static str), String> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Ok((
            "llama-b13710-bin-ubuntu-x64.tar.gz",
            "6ba5cdcfdaba4168a839c376a87619314eaa0fa2722d8e2653572556d8387c1c",
        ))
    } else if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Ok((
            "llama-b13710-bin-ubuntu-arm64.tar.gz",
            "e589a316a56925268b60adb13f9516f9f0a1d737b3175d5050fd1c925c70b8d8",
        ))
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Ok((
            "llama-b13710-bin-macos-arm64.tar.gz",
            "b7230e12bf630c17c6a152aed77c5c9f9e2e154203013c0e54d5c1be7febb55d",
        ))
    } else if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Ok((
            "llama-b13710-bin-win-cpu-x64.zip",
            "bcb60afc6f5d6ef4bb534fc150429d91862a2d1596aa6a7994a03464645d93b8",
        ))
    } else if cfg!(all(target_os = "windows", target_arch = "aarch64")) {
        Ok((
            "llama-b13710-bin-win-cpu-arm64.zip",
            "0f5475e2d74f1dfc12b3f5814426c0c7ec2c2e696717a6af470192e1300b06e7",
        ))
    } else {
        Err("No automatic llama.cpp build for this platform. Set WONDERFOLIO_LLAMA_CLI to a compatible llama-completion executable.".into())
    }
}

fn find_completion(dir: &Path) -> Option<PathBuf> {
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_completion(&path) {
                return Some(found);
            }
        } else if path
            .file_name()
            .is_some_and(|n| n == "llama-completion" || n == "llama-completion.exe")
        {
            return Some(path);
        }
    }
    None
}

fn prepare(root: &Path) -> Result<(PathBuf, PathBuf), String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let cli = if let Some(path) = std::env::var_os("WONDERFOLIO_LLAMA_CLI") {
        let path = PathBuf::from(path)
            .canonicalize()
            .map_err(|e| format!("Invalid llama-completion path: {e}"))?;
        if !path.is_file() {
            return Err("WONDERFOLIO_LLAMA_CLI must point to a file.".into());
        }
        path
    } else {
        let (name, sha) = asset()?;
        let runtime = root.join("llama-b13710");
        let ready = runtime.join(".ready");
        if !ready.exists() || find_completion(&runtime).is_none() {
            diagnostics::event("Downloading native llama.cpp runtime");
            let archive = root.join(name);
            local_ai::download(&format!("{RELEASE}/{name}"), &archive, sha)?;
            if runtime.exists() {
                fs::remove_dir_all(&runtime).map_err(|e| e.to_string())?;
            }
            fs::create_dir_all(&runtime).map_err(|e| e.to_string())?;
            if name.ends_with(".zip") {
                local_ai::unpack(&archive, &runtime)?;
            } else {
                let file = File::open(&archive).map_err(|e| e.to_string())?;
                let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
                tar.unpack(&runtime)
                    .map_err(|e| format!("Extracting llama.cpp failed: {e}"))?;
            }
            if find_completion(&runtime).is_none() {
                return Err("llama.cpp archive has no llama-completion executable.".into());
            }
            fs::write(&ready, b"1").map_err(|e| e.to_string())?;
            let _ = fs::remove_file(archive);
        }
        let cli = find_completion(&runtime).ok_or("llama-completion not found.")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&cli, fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        cli
    };
    let model = root.join(MODEL);
    if !model.exists() {
        diagnostics::event("Downloading Qwen scene model (about 1.12 GB)");
        local_ai::download(MODEL_URL, &model, MODEL_SHA)?;
    }
    Ok((
        cli.canonicalize().map_err(|e| e.to_string())?,
        std::path::absolute(model).map_err(|e| e.to_string())?,
    ))
}

struct TempFiles(Vec<PathBuf>);
impl Drop for TempFiles {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

pub fn complete(prompt: &str, schema: &Value) -> Result<Value, String> {
    let root = reading_store::data_root()?.join("local-ai");
    let (cli, model) = prepare(&root)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let prefix = root.join(format!("scene-{}-{stamp}", std::process::id()));
    let input = prefix.with_extension("prompt");
    let schema_file = prefix.with_extension("json");
    let _cleanup = TempFiles(vec![input.clone(), schema_file.clone()]);
    fs::write(&input, prompt).map_err(|e| e.to_string())?;
    fs::write(&schema_file, schema.to_string()).map_err(|e| e.to_string())?;
    diagnostics::event("Extracting visual scene with native llama.cpp");
    local_ai::set_progress("Extracting the scene with Qwen…");
    let mut command = Command::new(&cli);
    command
        .arg("-m")
        .arg(model)
        .arg("-f")
        .arg(std::path::absolute(&input).map_err(|e| e.to_string())?)
        .arg("--json-schema-file")
        .arg(std::path::absolute(&schema_file).map_err(|e| e.to_string())?)
        .args([
            "--no-conversation",
            "--no-display-prompt",
            "--simple-io",
            "--no-escape",
            "--no-warmup",
            "--temp",
            "0",
            "-n",
            "900",
            "-c",
            "8192",
            "-ngl",
            "0",
        ]);
    if let Some(parent) = cli.parent() {
        command.current_dir(parent);
    }
    let output = command
        .output()
        .map_err(|e| format!("Starting llama-completion failed: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "Native scene extraction failed ({}).",
            output.status
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let start = text
        .find('{')
        .ok_or("Native scene model returned no JSON.")?;
    serde_json::Deserializer::from_str(&text[start..])
        .into_iter::<Value>()
        .next()
        .ok_or("Native scene model returned no JSON.")?
        .map_err(|_| "Native scene model returned invalid JSON.".into())
}
