use anyhow::{anyhow, Result};
use image::{imageops, GrayImage};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelInfo {
    #[serde(default = "default_size")]
    pub size: u32,
    #[serde(default = "default_mean")]
    pub mean: [f32; 3],
    #[serde(default = "default_std")]
    pub std: [f32; 3],
    #[serde(default = "default_threshold")]
    pub threshold: f32,
    #[serde(default)]
    pub name: String,
}

fn default_size() -> u32 {
    224
}
fn default_mean() -> [f32; 3] {
    [0.485, 0.456, 0.406]
}
fn default_std() -> [f32; 3] {
    [0.229, 0.224, 0.225]
}
fn default_threshold() -> f32 {
    0.90
}

impl Default for ModelInfo {
    fn default() -> Self {
        ModelInfo { size: 224, mean: default_mean(), std: default_std(), threshold: default_threshold(), name: String::new() }
    }
}

impl ModelInfo {
    pub fn for_model(path: &str) -> ModelInfo {
        std::fs::read_to_string(format!("{path}.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
}

#[cfg(feature = "vision")]
mod imp {
    use super::*;
    use tract_onnx::prelude::*;

    pub struct Embedder {
        plan: std::sync::Arc<TypedRunnableModel>,
        pub info: ModelInfo,
        cls: bool,
    }

    impl Embedder {
        pub fn load(path: &str) -> Result<Embedder> {
            let info = ModelInfo::for_model(path);
            let s = info.size as usize;
            let mut model = tract_onnx::onnx().model_for_path(path)?.with_input_fact(0, f32::fact([1, 3, s, s]).into())?;
            let pool = model
                .nodes()
                .iter()
                .filter(|n| n.op.name().contains("GlobalAveragePool") || n.op.name().contains("GlobalAvgPool"))
                .map(|n| n.id)
                .last();
            let mut cls = false;
            if let Some(p) = pool {
                model.select_output_outlets(&[OutletId::new(p, 0)])?;
            } else {
                let outs = model.output_outlets()?.to_vec();
                let pick = outs
                    .iter()
                    .find(|o| {
                        let label = model.outlet_label(**o).unwrap_or("").to_lowercase();
                        label.contains("pooler") || label.contains("embed") || model.node(o.node).name.to_lowercase().contains("pooler")
                    })
                    .copied();
                match pick {
                    Some(o) => model.select_output_outlets(&[o])?,
                    None => {
                        model.select_output_outlets(&[*outs.first().ok_or_else(|| anyhow!("model has no outputs"))?])?;
                        cls = true;
                    }
                }
            }
            let plan = model.into_optimized()?.into_runnable()?;
            Ok(Embedder { plan, info, cls })
        }

        pub fn embed(&self, g: &GrayImage) -> Result<Vec<i8>> {
            let n = self.info.size;
            let s = imageops::resize(g, n, n, imageops::FilterType::Triangle);
            let (mean, std) = (self.info.mean, self.info.std);
            let t: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, n as usize, n as usize), |(_, c, y, x)| {
                (s.get_pixel(x as u32, y as u32)[0] as f32 / 255.0 - mean[c]) / std[c]
            })
            .into();
            let out = self.plan.run(tvec!(t.into()))?;
            let view = out[0].to_plain_array_view::<f32>()?;
            let shape = view.shape().to_vec();
            let all: Vec<f32> = view.iter().copied().collect();
            let v: Vec<f32> = if self.cls && shape.len() == 3 { all[..shape[2]].to_vec() } else { all };
            let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
            let scale = 127.0 * (v.len() as f32).sqrt() / 8.0;
            Ok(v.iter().map(|x| ((x / norm) * scale).round().clamp(-127.0, 127.0) as i8).collect())
        }
    }
}

#[cfg(not(feature = "vision"))]
mod imp {
    use super::*;
    pub struct Embedder {
        pub info: ModelInfo,
    }
    impl Embedder {
        pub fn load(_path: &str) -> Result<Embedder> {
            Err(anyhow!("built without vision support"))
        }
        pub fn embed(&self, _g: &GrayImage) -> Result<Vec<i8>> {
            Err(anyhow!("built without vision support"))
        }
    }
}

pub use imp::Embedder;

pub fn cosine(a: &[i8], b: &[i8]) -> f32 {
    let mut d = 0i32;
    let mut na = 0i32;
    let mut nb = 0i32;
    for (x, y) in a.iter().zip(b.iter()) {
        d += *x as i32 * *y as i32;
        na += *x as i32 * *x as i32;
        nb += *y as i32 * *y as i32;
    }
    if na == 0 || nb == 0 {
        return 0.0;
    }
    d as f32 / ((na as f32).sqrt() * (nb as f32).sqrt())
}
