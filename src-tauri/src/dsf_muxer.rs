use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

struct SigmaDelta2nd {
    i1: f64,
    i2: f64,
    prev_out: f64,
}

impl SigmaDelta2nd {
    fn new() -> Self {
        Self { i1: 0.0, i2: 0.0, prev_out: 0.0 }
    }

    #[inline]
    fn step(&mut self, input: f64) -> u8 {
        // Blago prigušenje (-3 dB) sprječava nestabilnost 1-bitnog modulatora na vrhovima
        let x = (input * 0.707).clamp(-0.95, 0.95);
        self.i1 += x - self.prev_out;
        self.i2 += self.i1 - self.prev_out;
        if self.i2 >= 0.0 {
            self.prev_out = 1.0;
            1
        } else {
            self.prev_out = -1.0;
            0
        }
    }
}

pub fn pcm_f32_to_dsf(
    raw_pcm_path: &Path,
    output_dsf_path: &Path,
    dsd_rate: u32,
    channels: u32,
) -> Result<(), String> {
    let file = File::open(raw_pcm_path)
        .map_err(|e| format!("Greška pri otvaranju privremene PCM datoteke: {}", e))?;
    let mut input = BufReader::new(file);
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes).map_err(|e| e.to_string())?;

    let ch_count = channels.max(1) as usize;
    let total_floats = bytes.len() / 4;
    let frames_in = total_floats / ch_count;

    if frames_in == 0 {
        return Err("FFmpeg je generirao prazan PCM tok.".to_string());
    }

    // FFmpeg šalje PCM na 1/8 ciljanog DSD ratea (npr. 352800 Hz za 2822400 Hz DSD64)
    // Svaki PCM uzorak pretvaramo u 8 DSD bitova = točno 1 DSD bajt (LSB-first)
    let mut modulators: Vec<SigmaDelta2nd> = (0..ch_count).map(|_| SigmaDelta2nd::new()).collect();
    let mut dsd_channels: Vec<Vec<u8>> = vec![Vec::with_capacity(frames_in); ch_count];

    for frame in 0..frames_in {
        for ch in 0..ch_count {
            let idx = (frame * ch_count + ch) * 4;
            let sample = f32::from_le_bytes([
                bytes[idx],
                bytes[idx + 1],
                bytes[idx + 2],
                bytes[idx + 3],
            ]) as f64;

            let mut dsd_byte: u8 = 0;
            for bit in 0..8 {
                let b = modulators[ch].step(sample);
                dsd_byte |= b << bit; // DSF zahtijeva LSB-first
            }
            dsd_channels[ch].push(dsd_byte);
        }
    }

    let block_size: usize = 4096;
    let bytes_per_channel = frames_in;
    let total_blocks = (bytes_per_channel + block_size - 1) / block_size;
    let padded_bytes_per_channel = total_blocks * block_size;
    let total_audio_data_size = (padded_bytes_per_channel * ch_count) as u64;
    let sample_count = (bytes_per_channel as u64) * 8;

    let dsd_chunk_size: u64 = 28;
    let fmt_chunk_size: u64 = 52;
    let data_chunk_header_size: u64 = 12;
    let total_file_size =
        dsd_chunk_size + fmt_chunk_size + data_chunk_header_size + total_audio_data_size;

    let out_file = File::create(output_dsf_path)
        .map_err(|e| format!("Greška pri kreiranju .dsf datoteke: {}", e))?;
    let mut out = BufWriter::new(out_file);

    // 1. DSD Chunk
    out.write_all(b"DSD ").map_err(|e| e.to_string())?;
    out.write_all(&dsd_chunk_size.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&total_file_size.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&0u64.to_le_bytes()).map_err(|e| e.to_string())?;

    // 2. fmt Chunk
    out.write_all(b"fmt ").map_err(|e| e.to_string())?;
    out.write_all(&fmt_chunk_size.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&1u32.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&(if ch_count == 1 { 1u32 } else { 2u32 }).to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&(ch_count as u32).to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&dsd_rate.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&1u32.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&sample_count.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&(block_size as u32).to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?;

    // 3. data Chunk
    out.write_all(b"data").map_err(|e| e.to_string())?;
    out.write_all(&(data_chunk_header_size + total_audio_data_size).to_le_bytes()).map_err(|e| e.to_string())?;

    for block_idx in 0..total_blocks {
        for ch in 0..ch_count {
            let start = block_idx * block_size;
            let end = (start + block_size).min(bytes_per_channel);
            if start < bytes_per_channel {
                out.write_all(&dsd_channels[ch][start..end]).map_err(|e| e.to_string())?;
                let written = end - start;
                if written < block_size {
                    out.write_all(&vec![0x69u8; block_size - written]).map_err(|e| e.to_string())?; // 0x69 je DSD tišina
                }
            } else {
                out.write_all(&vec![0x69u8; block_size]).map_err(|e| e.to_string())?;
            }
        }
    }

    out.flush().map_err(|e| e.to_string())?;
    let _ = fs::remove_file(raw_pcm_path);
    Ok(())
}
