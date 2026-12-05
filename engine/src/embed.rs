use anyhow::{anyhow, Result};
use image::{imageops, GrayImage};

#[cfg(feature = "vision")]
mod imp {
    use super::*;
    use tract_onnx::prelude::*;

    pub struct Embedder {
        plan: std::sync::Arc<TypedRunnableModel>,
    }

    impl Embedder {
        pub fn load(path: &str) -> Result<Embedder> {
            let mut model = tract_onnx::onnx().model_for_path(path)?.with_input_fact(0, f32::fact([1, 3, 224, 224]).into())?;
            let pool = model
                .nodes()
                .iter()
                .filter(|n| n.op.name().contains("GlobalAveragePool") || n.op.name().contains("GlobalAvgPool"))
                .map(|n| n.id)
                .last()
                .ok_or_else(|| anyhow!("no pooling layer in model"))?;
            model.select_output_outlets(&[OutletId::new(pool, 0)])?;
            let plan = model.into_optimized()?.into_runnable()?;
            Ok(Embedder { plan })
        }

        pub fn embed(&self, g: &GrayImage) -> Result<Vec<i8>> {
            let s = imageops::resize(g, 224, 224, imageops::FilterType::Triangle);
            let mean = [0.485f32, 0.456, 0.406];
            let std = [0.229f32, 0.224, 0.225];
            let t: Tensor = tract_ndarray::Array4::from_shape_fn((1, 3, 224, 224), |(_, c, y, x)| {
                (s.get_pixel(x as u32, y as u32)[0] as f32 / 255.0 - mean[c]) / std[c]
            })
            .into();
            let out = self.plan.run(tvec!(t.into()))?;
            let v: Vec<f32> = out[0].to_plain_array_view::<f32>()?.iter().copied().collect();
            let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
            Ok(v.iter().map(|x| ((x / norm) * 127.0 * 4.0).round().clamp(-127.0, 127.0) as i8).collect())
        }
    }
}

#[cfg(not(feature = "vision"))]
mod imp {
    use super::*;
    pub struct Embedder;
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
