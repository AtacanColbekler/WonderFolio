//! Optional FLUX.3 Image Klein Q4 components.
use std::path::{Path, PathBuf};

use crate::{diagnostics, local_ai};

pub struct Components {
    pub diffusion: PathBuf,
    pub encoder: PathBuf,
    pub vae: PathBuf,
}

fn component(root: &Path, name: &str, url: &str, sha: &str) -> Result<PathBuf, String> {
    let path = root.join(name);
    if !path.exists() {
        diagnostics::event(&format!("Downloading FLUX.3 component: {name}"));
        local_ai::download(url, &path, sha)?;
    }
    std::path::absolute(path).map_err(|e| e.to_string())
}

pub fn prepare(root: &Path) -> Result<Components, String> {
    let diffusion = component(
        root,
        "flux3-image-klein-Q4_0.gguf",
        "https://huggingface.co/leejet/flux-3-image-klein-GGUF/resolve/main/flux3-image-klein-Q4_0.gguf",
        "22d0b1fa05f5ef63fa68eebe801a680e0456cb786af28be5952e10fb5c9004b2",
    )?;
    let encoder = component(
        root,
        "Qwen3VL-4B-Instruct-Q4_K_M.gguf",
        "https://huggingface.co/Qwen/Qwen3-VL-4B-Instruct-GGUF/resolve/main/Qwen3VL-4B-Instruct-Q4_K_M.gguf",
        "66358cb18bb6b3b1b6675aa412c7a88ef01d228f481184d13668e5201c730a0a",
    )?;
    let vae = component(
        root,
        "flux2_ae.safetensors",
        "https://huggingface.co/nvidia/PiD/resolve/main/checkpoints/flux2_ae.safetensors",
        "868fe7b343cc8f3a19dbcfcafbc3d5f888802be3f89bd81b65b3621a066ce8f3",
    )?;
    Ok(Components {
        diffusion,
        encoder,
        vae,
    })
}
