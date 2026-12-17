use crate::config;
use ort::session::Session;
use ort::value::Tensor;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::OnceLock;
use tauri::AppHandle;

const SAMPLE_RATE: i64 = 16_000;
const CHUNK_SAMPLES: usize = 512;
const CONTEXT_SAMPLES: usize = 64;
const FRAME_MS: u32 = 20;

static ORT_ENV: OnceLock<Result<(), String>> = OnceLock::new();

fn ensure_ort(dll_path: &Path) -> Result<(), String> {
    ORT_ENV
        .get_or_init(|| {
            ort::init_from(dll_path.to_string_lossy().to_string())
                .commit()
                .map(|_| ())
                .map_err(|e| {
                    format!(
                        "Could not load ONNX Runtime from {}: {e}",
                        dll_path.display()
                    )
                })
        })
        .clone()
}

enum VadModel {
    /// Silero VAD 5.x: `input [1,576]`, `state [2,1,128]`, `sr` scalar -> `output`, `stateN`.
    V5 { state: Vec<f32> },
    /// Silero VAD 4.x fallback: `input [1,576]`, `h [2,1,64]`, `c [2,1,64]` -> `output`, `hn`, `cn`.
    V4 { h: Vec<f32>, c: Vec<f32> },
}

/// Silero VAD with the 64-sample context window carried between 512-sample chunks.
pub struct SileroVad {
    session: Session,
    model: VadModel,
    context: Vec<f32>,
    pending: Vec<f32>,
    broken: bool,
}

impl SileroVad {
    pub fn new(app: &AppHandle) -> Result<Self, String> {
        let model_path = config::locate_resource(app, "silero_vad.onnx").ok_or_else(|| {
            "Silero VAD model (silero_vad.onnx) was not found. Run scripts/fetch-resources.ps1 and rebuild.".to_string()
        })?;
        let dll_path = config::locate_resource(app, "onnxruntime.dll").ok_or_else(|| {
            "ONNX Runtime (onnxruntime.dll) was not found. Run scripts/fetch-resources.ps1 and rebuild.".to_string()
        })?;

        ensure_ort(&dll_path)?;

        let session = Session::builder()
            .map_err(|e| format!("Could not create ONNX Runtime session builder: {e}"))?
            .with_intra_threads(1)
            .map_err(|e| format!("Could not configure ONNX Runtime session: {e}"))?
            .commit_from_file(&model_path)
            .map_err(|e| format!("Could not load Silero VAD model {}: {e}", model_path.display()))?;

        let has = |name: &str| session.inputs.iter().any(|input| input.name == name);
        let model = if has("state") && has("sr") {
            VadModel::V5 {
                state: vec![0.0; 2 * 1 * 128],
            }
        } else if has("h") && has("c") {
            VadModel::V4 {
                h: vec![0.0; 2 * 1 * 64],
                c: vec![0.0; 2 * 1 * 64],
            }
        } else {
            return Err(
                "Unsupported Silero VAD model: expected inputs `input`, `state`, `sr` (v5) or `h`, `c` (v4)."
                    .to_string(),
            );
        };

        Ok(Self {
            session,
            model,
            context: vec![0.0; CONTEXT_SAMPLES],
            pending: Vec::with_capacity(CHUNK_SAMPLES + 320),
            broken: false,
        })
    }

    fn infer_chunk(&self, chunk: &[f32]) -> ort::Result<(f32, VadModel)> {
        let mut input = Vec::with_capacity(CONTEXT_SAMPLES + CHUNK_SAMPLES);
        input.extend_from_slice(&self.context);
        input.extend_from_slice(chunk);

        let session = &self.session;
        match &self.model {
            VadModel::V5 { state } => {
                let input_t = Tensor::from_array((
                    vec![1i64, (CONTEXT_SAMPLES + CHUNK_SAMPLES) as i64],
                    input,
                ))?;
                let state_t = Tensor::from_array((vec![2i64, 1i64, 128i64], state.clone()))?;
                let sr_t = Tensor::from_array((Vec::<i64>::new(), vec![SAMPLE_RATE]))?;
                let outputs = session.run(ort::inputs![
                    "input" => input_t,
                    "state" => state_t,
                    "sr" => sr_t
                ]?)?;
                let (_, out) = outputs["output"].try_extract_raw_tensor::<f32>()?;
                let prob = out.first().copied().unwrap_or(0.0);
                let (_, next_state) = outputs["stateN"].try_extract_raw_tensor::<f32>()?;
                Ok((
                    prob,
                    VadModel::V5 {
                        state: next_state.to_vec(),
                    },
                ))
            }
            VadModel::V4 { h, c } => {
                let input_t = Tensor::from_array((
                    vec![1i64, (CONTEXT_SAMPLES + CHUNK_SAMPLES) as i64],
                    input,
                ))?;
                let h_t = Tensor::from_array((vec![2i64, 1i64, 64i64], h.clone()))?;
                let c_t = Tensor::from_array((vec![2i64, 1i64, 64i64], c.clone()))?;
                let outputs = session.run(ort::inputs![
                    "input" => input_t,
                    "h" => h_t,
                    "c" => c_t
                ]?)?;
                let (_, out) = outputs["output"].try_extract_raw_tensor::<f32>()?;
                let prob = out.first().copied().unwrap_or(0.0);
                let (_, next_h) = outputs["hn"].try_extract_raw_tensor::<f32>()?;
                let (_, next_c) = outputs["cn"].try_extract_raw_tensor::<f32>()?;
                Ok((
                    prob,
                    VadModel::V4 {
                        h: next_h.to_vec(),
                        c: next_c.to_vec(),
                    },
                ))
            }
        }
    }

    fn run_chunk(&mut self, chunk: &[f32]) -> Result<f32, String> {
        let (prob, next_model) = self
            .infer_chunk(chunk)
            .map_err(|e| format!("Silero VAD inference failed: {e}"))?;
        self.model = next_model;
        // Carry the last 64 samples of the newest chunk as context for the next window.
        self.context
            .copy_from_slice(&chunk[chunk.len() - CONTEXT_SAMPLES..]);
        Ok(prob.clamp(0.0, 1.0))
    }

    /// Feed one 20 ms i16 frame. Returns the newest speech probability when a 512-sample
    /// window completed on this call.
    pub fn push_frame(&mut self, frame: &[i16]) -> Option<f32> {
        if self.broken {
            return Some(1.0);
        }
        self.pending
            .extend(frame.iter().map(|&sample| sample as f32 / 32768.0));
        let mut last = None;
        while self.pending.len() >= CHUNK_SAMPLES {
            let chunk: Vec<f32> = self.pending.drain(..CHUNK_SAMPLES).collect();
            match self.run_chunk(&chunk) {
                Ok(prob) => last = Some(prob),
                Err(err) => {
                    tracing::warn!("{err}; disabling VAD gating and sending all audio");
                    self.broken = true;
                    self.pending.clear();
                    return Some(1.0);
                }
            }
        }
        last
    }
}

/// Hysteresis gate around Silero VAD: 500 ms pre-roll, 600 ms hangover, 0.5 threshold.
/// Audio is only streamed to Deepgram while speech (plus padding) is present.
pub struct VadGate {
    preroll: VecDeque<Vec<i16>>,
    speaking: bool,
    silence_ms: u32,
    last_prob: f32,
    threshold: f32,
    hangover_ms: u32,
    preroll_ms: u32,
}

impl Default for VadGate {
    fn default() -> Self {
        Self::new()
    }
}

impl VadGate {
    pub fn new() -> Self {
        Self {
            preroll: VecDeque::with_capacity(32),
            speaking: false,
            silence_ms: 0,
            last_prob: 0.0,
            threshold: 0.5,
            hangover_ms: 600,
            preroll_ms: 500,
        }
    }

    pub fn process(&mut self, vad: &mut SileroVad, frame: &[i16], out: &mut Vec<Vec<i16>>) {
        out.clear();
        if let Some(prob) = vad.push_frame(frame) {
            self.last_prob = prob;
        }

        if self.last_prob >= self.threshold {
            self.silence_ms = 0;
            if !self.speaking {
                self.speaking = true;
                while let Some(preroll_frame) = self.preroll.pop_front() {
                    out.push(preroll_frame);
                }
            }
            out.push(frame.to_vec());
        } else if self.speaking {
            self.silence_ms += FRAME_MS;
            if self.silence_ms <= self.hangover_ms {
                out.push(frame.to_vec());
            } else {
                self.speaking = false;
                self.silence_ms = 0;
            }
        } else {
            self.preroll.push_back(frame.to_vec());
            let max_frames = (self.preroll_ms / FRAME_MS) as usize;
            while self.preroll.len() > max_frames {
                self.preroll.pop_front();
            }
        }
    }
}
