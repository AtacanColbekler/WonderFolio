//! On-demand native stable-diffusion.cpp runtime.
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::{diagnostics, flux, reading_store, scene_ai};

const RELEASE: &str =
    "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1282-96eeca1";
const MODEL_URL: &str =
    "https://huggingface.co/samoudi/sd-turbo-gguf/resolve/main/sd_turbo_q4_0.gguf";
const MODEL_SHA: &str = "d069ef2b2d3d5c2465662d706c242a1016db56163c109bd7e3008a94cdd00359";

static PROGRESS: OnceLock<Mutex<String>> = OnceLock::new();

pub(crate) fn set_progress(message: impl Into<String>) {
    if let Ok(mut progress) = PROGRESS.get_or_init(Default::default).lock() {
        *progress = message.into();
    }
}

pub(crate) fn progress() -> String {
    PROGRESS
        .get_or_init(Default::default)
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

struct ClearProgress;
impl Drop for ClearProgress {
    fn drop(&mut self) {
        set_progress("");
    }
}

fn runtime_asset() -> Result<(&'static str, &'static str), String> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Ok((
            "sd-master-96eeca1-bin-win-vulkan-x64.zip",
            "d485f1439d70c6f2d7a768e2e69206281e591fc448da7da2cca22a8b23ac1550",
        ))
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Ok((
            "sd-master-96eeca1-bin-Linux-Ubuntu-24.04-x86_64-vulkan.zip",
            "41b110fb4f4f5c5fbea606f2fdebca290f786f496052ac6f8776733da2a8e188",
        ))
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Ok((
            "sd-master-96eeca1-bin-Darwin-macOS-26.7.3-arm64.zip",
            "d247ca790ed680ae6c802e9b7817fcbc4d6c681647337ebcfc96b2fa86248923",
        ))
    } else {
        Err("No bundled native runtime for this platform. Set WONDERFOLIO_SD_CLI to your sd-cli executable.".into())
    }
}

pub(crate) fn download(url: &str, path: &Path, expected_sha: &str) -> Result<(), String> {
    let temp = path.with_extension("download");
    let result = (|| -> Result<(), String> {
        let agent = ureq::Agent::new_with_config(
            ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(7200)))
                .build(),
        );
        let response = agent
            .get(url)
            .call()
            .map_err(|e| format!("Download failed: {e}"))?;
        let body = response.into_body();
        let total = body.content_length();
        let mut reader = body.into_reader();
        let name = path.to_string_lossy().to_ascii_lowercase();
        let label = if name.contains("qwen3vl") {
            "FLUX text encoder"
        } else if name.contains("flux3") {
            "FLUX diffusion model"
        } else if name.contains("flux2_ae") {
            "FLUX VAE"
        } else if name.contains("qwen") {
            "scene model"
        } else if path.to_string_lossy().contains("sd_turbo") {
            "image model"
        } else {
            "native runtime"
        };
        let mut received = 0u64;
        let mut last_update = u64::MAX;
        let mut file = File::create(&temp).map_err(|e| e.to_string())?;
        let mut hash = Sha256::new();
        let mut buf = vec![0u8; 1024 * 1024];
        loop {
            let count = reader
                .read(&mut buf)
                .map_err(|e| format!("Download interrupted: {e}"))?;
            if count == 0 {
                break;
            }
            io::Write::write_all(&mut file, &buf[..count]).map_err(|e| e.to_string())?;
            hash.update(&buf[..count]);
            received += count as u64;
            let update = total
                .filter(|n| *n > 0)
                .map(|n| received * 100 / n)
                .unwrap_or(received / (16 * 1024 * 1024));
            if update != last_update {
                let amount = if total.is_some_and(|n| n > 0) {
                    format!("{update}%")
                } else {
                    format!("{} MB", received / (1024 * 1024))
                };
                set_progress(format!("Downloading {label} · {amount}"));
                last_update = update;
            }
        }
        drop(file);
        let actual: String = hash
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        if actual != expected_sha {
            return Err("Downloaded file checksum did not match.".into());
        }
        fs::rename(&temp, path).map_err(|e| e.to_string())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}

fn find_cli(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_cli(&path) {
                return Some(found);
            }
        } else if path
            .file_name()
            .is_some_and(|name| name == "sd-cli" || name == "sd-cli.exe")
        {
            return Some(path);
        }
    }
    None
}

pub(crate) fn unpack(archive: &Path, directory: &Path) -> Result<(), String> {
    let mut zip = zip::ZipArchive::new(File::open(archive).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Invalid runtime archive: {e}"))?;
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    for index in 0..zip.len() {
        let mut item = zip.by_index(index).map_err(|e| e.to_string())?;
        let name = item
            .enclosed_name()
            .ok_or("Invalid archive entry")?
            .to_owned();
        let path = directory.join(name);
        if item.is_dir() {
            fs::create_dir_all(&path).map_err(|e| e.to_string())?;
        } else {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let mut file = File::create(&path).map_err(|e| e.to_string())?;
            io::copy(&mut item, &mut file).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn prepare_runtime(root: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let cli = if let Some(path) = std::env::var_os("WONDERFOLIO_SD_CLI") {
        let path = PathBuf::from(path)
            .canonicalize()
            .map_err(|e| format!("Invalid sd-cli path: {e}"))?;
        if !path.is_file() {
            return Err("WONDERFOLIO_SD_CLI must point to a file.".into());
        }
        path
    } else {
        let (asset, sha) = runtime_asset()?;
        let runtime = root.join("runtime-96eeca1");
        let ready = runtime.join(".ready");
        if !ready.exists() || find_cli(&runtime).is_none() {
            diagnostics::event("Downloading native image runtime");
            let archive = root.join("runtime.zip");
            download(&format!("{RELEASE}/{asset}"), &archive, sha)?;
            if runtime.exists() {
                fs::remove_dir_all(&runtime).map_err(|e| e.to_string())?;
            }
            unpack(&archive, &runtime)?;
            if find_cli(&runtime).is_none() {
                return Err("Native runtime archive did not contain sd-cli.".into());
            }
            fs::write(&ready, b"1").map_err(|e| e.to_string())?;
            let _ = fs::remove_file(archive);
        }
        let cli = find_cli(&runtime).ok_or("Native runtime archive did not contain sd-cli.")?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&cli, fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        cli
    };
    cli.canonicalize().map_err(|e| e.to_string())
}

fn prepare_sd_model(root: &Path) -> Result<PathBuf, String> {
    let model = root.join("sd_turbo_q4_0.gguf");
    if !model.exists() {
        diagnostics::event("Downloading SD Turbo Q4 model (about 1.85 GB)");
        download(MODEL_URL, &model, MODEL_SHA)?;
    }
    std::path::absolute(model).map_err(|e| e.to_string())
}

pub fn generate(title: &str, page: &str, backend: &str, destination: &Path) -> Result<(), String> {
    let _progress = ClearProgress;
    set_progress("Preparing local scene model…");
    let is_flux = matches!(backend, "flux3-cpu" | "flux3-auto");
    let prompt = scene_ai::extract(title, page, is_flux)?;
    let root = reading_store::data_root()?.join("local-ai");
    set_progress("Preparing local image model…");
    let cli = prepare_runtime(&root)?;
    let temp = std::path::absolute(destination.with_extension("local-tmp.png"))
        .map_err(|e| e.to_string())?;
    let _ = fs::remove_file(&temp);
    let mut command = Command::new(&cli);
    if is_flux {
        let components = flux::prepare(&root)?;
        diagnostics::event("Generating image with native FLUX.3 Klein Q4");
        set_progress("Generating image with FLUX.3 Klein…");
        command
            .arg("--diffusion-model")
            .arg(components.diffusion)
            .arg("--llm")
            .arg(components.encoder)
            .arg("--vae")
            .arg(components.vae)
            .args([
                "-p",
                &prompt,
                "-W",
                "1024",
                "-H",
                "768",
                "--steps",
                "16",
                "--cfg-scale",
                "1.0",
                "--sampling-method",
                "euler",
                "-o",
            ])
            .arg(&temp);
        if backend == "flux3-auto" {
            command.arg("--offload-to-cpu");
        }
    } else {
        let model = prepare_sd_model(&root)?;
        diagnostics::event("Generating image with native SD Turbo Q4");
        set_progress("Generating image with SD Turbo…");
        command
            .arg("-m")
            .arg(model)
            .args([
                "-p",
                &prompt,
                "-W",
                "512",
                "-H",
                "512",
                "--steps",
                "4",
                "--cfg-scale",
                "1.0",
                "--sampling-method",
                "euler_a",
                "-o",
            ])
            .arg(&temp);
    }
    if matches!(backend, "cpu" | "flux3-cpu") {
        command.args(["--backend", "cpu"]);
    }
    if let Some(parent) = cli.parent() {
        command.current_dir(parent);
    }
    let output = command
        .output()
        .map_err(|e| format!("Starting sd-cli failed: {e}"))?;
    if !output.status.success() {
        let _ = fs::remove_file(&temp);
        let detail = String::from_utf8_lossy(&output.stderr);
        let tail: String = detail
            .chars()
            .rev()
            .take(1200)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        return Err(format!(
            "Native image generation failed ({}): {tail}",
            output.status
        ));
    }
    image::open(&temp).map_err(|e| format!("Invalid native image: {e}"))?;
    fs::rename(&temp, destination).map_err(|e| format!("Moving local image failed: {e}"))
}
