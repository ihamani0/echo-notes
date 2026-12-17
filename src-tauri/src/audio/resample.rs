//! Converts captured WASAPI endpoint audio (any mix format) into 16 kHz mono
//! 20 ms i16 frames (320 samples) for Silero VAD and Deepgram.

use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

pub const OUT_RATE: u32 = 16_000;
pub const FRAME_SAMPLES: usize = 320; // 20 ms at 16 kHz

pub struct StreamConverter {
    channels: usize,
    is_float: bool,
    bytes_per_sample: usize,
    block_align: usize,
    resampler: Option<SincFixedIn<f32>>,
    chunk_size: usize,
    in_buf: Vec<f32>,
    out_buf: Vec<f32>,
}

impl StreamConverter {
    pub fn new(
        sample_rate: u32,
        channels: u16,
        is_float: bool,
        bits_per_sample: u16,
        block_align: u16,
    ) -> Result<Self, String> {
        let channels = channels as usize;
        let block_align = block_align as usize;
        let bits = bits_per_sample as usize;

        if channels == 0 || block_align == 0 {
            return Err("Audio device reported an invalid mix format.".to_string());
        }
        if block_align % channels != 0 {
            return Err("Audio device reported an inconsistent block alignment.".to_string());
        }
        if sample_rate < 8000 {
            return Err(format!("Unsupported audio sample rate: {sample_rate} Hz."));
        }

        let bytes_per_sample = block_align / channels;
        if is_float {
            if !(bits == 32 || bits == 64) || bytes_per_sample != bits / 8 {
                return Err(format!(
                    "Unsupported float audio format ({bits}-bit, {bytes_per_sample} bytes/sample)."
                ));
            }
        } else if !matches!(bits, 8 | 16 | 24 | 32) || bytes_per_sample != bits / 8 {
            return Err(format!(
                "Unsupported PCM audio format ({bits}-bit, {bytes_per_sample} bytes/sample)."
            ));
        }

        let (resampler, chunk_size) = if sample_rate == OUT_RATE {
            (None, 0)
        } else {
            let chunk_size = (sample_rate as usize / 100).max(1); // 10 ms of input audio
            let ratio = OUT_RATE as f64 / sample_rate as f64;
            let params = SincInterpolationParameters {
                sinc_len: 128,
                f_cutoff: 0.95,
                oversampling_factor: 128,
                interpolation: SincInterpolationType::Linear,
                window: WindowFunction::BlackmanHarris2,
            };
            let resampler = SincFixedIn::<f32>::new(ratio, 1.0, params, chunk_size, 1)
                .map_err(|e| format!("Could not create audio resampler: {e}"))?;
            (Some(resampler), chunk_size)
        };

        Ok(Self {
            channels,
            is_float,
            bytes_per_sample,
            block_align,
            resampler,
            chunk_size,
            in_buf: Vec::with_capacity(chunk_size * 2),
            out_buf: Vec::with_capacity(OUT_RATE as usize / 10),
        })
    }

    pub fn block_align(&self) -> usize {
        self.block_align
    }

    /// Decode one interleaved packet and downmix every frame to mono.
    pub fn push_bytes(&mut self, data: &[u8]) -> Result<(), String> {
        if data.len() < self.block_align {
            return Ok(());
        }
        for frame in data.chunks_exact(self.block_align) {
            let mut sum = 0.0f32;
            for channel in 0..self.channels {
                let offset = channel * self.bytes_per_sample;
                sum += self.decode_sample(&frame[offset..offset + self.bytes_per_sample])?;
            }
            let mono = sum / self.channels as f32;
            self.push_mono(mono)?;
        }
        Ok(())
    }

    /// Feed `frames` silent mono frames (used for WASAPI silent-packet flags).
    pub fn push_silence(&mut self, frames: usize) -> Result<(), String> {
        for _ in 0..frames {
            self.push_mono(0.0)?;
        }
        Ok(())
    }

    fn decode_sample(&self, sample: &[u8]) -> Result<f32, String> {
        if self.is_float {
            match sample.len() {
                4 => Ok(f32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]])),
                8 => {
                    let bytes: [u8; 8] = sample
                        .try_into()
                        .map_err(|_| "Invalid f64 sample size".to_string())?;
                    Ok(f64::from_le_bytes(bytes) as f32)
                }
                n => Err(format!("Unsupported float sample size: {n} bytes")),
            }
        } else {
            match sample.len() {
                1 => Ok((sample[0] as i8) as f32 / 128.0),
                2 => Ok(i16::from_le_bytes([sample[0], sample[1]]) as f32 / 32768.0),
                3 => {
                    let raw = (sample[0] as i32) | ((sample[1] as i32) << 8) | ((sample[2] as i32) << 16);
                    let signed = (raw << 8) >> 8;
                    Ok(signed as f32 / 8_388_608.0)
                }
                4 => Ok(i32::from_le_bytes([sample[0], sample[1], sample[2], sample[3]]) as f32
                    / 2_147_483_648.0),
                n => Err(format!("Unsupported PCM sample size: {n} bytes")),
            }
        }
    }

    fn push_mono(&mut self, sample: f32) -> Result<(), String> {
        if let Some(resampler) = self.resampler.as_mut() {
            self.in_buf.push(sample);
            while self.in_buf.len() >= self.chunk_size {
                let chunk: Vec<f32> = self.in_buf.drain(..self.chunk_size).collect();
                let out = resampler
                    .process(&[chunk.as_slice()], None)
                    .map_err(|e| format!("Audio resampling failed: {e}"))?;
                if let Some(channel) = out.first() {
                    self.out_buf.extend_from_slice(channel);
                }
            }
        } else {
            self.out_buf.push(sample);
        }
        Ok(())
    }

    /// Take every complete 320-sample (20 ms) frame accumulated so far.
    pub fn take_frames(&mut self) -> Vec<Vec<i16>> {
        let mut frames = Vec::new();
        while self.out_buf.len() >= FRAME_SAMPLES {
            let chunk: Vec<f32> = self.out_buf.drain(..FRAME_SAMPLES).collect();
            let frame = chunk
                .into_iter()
                .map(|sample| (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16)
                .collect();
            frames.push(frame);
        }
        frames
    }
}
