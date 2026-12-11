use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::Path;

pub fn wrap_raw_dsd_to_dsf(
    raw_dsd_path: &Path,
    output_dsf_path: &Path,
    sample_rate: u32,
    channels: u32,
) -> Result<(), String> {
    let file = File::open(raw_dsd_path)
        .map_err(|e| format!("Greška pri otvaranju privremene DSD datoteke: {}", e))?;
    let mut input = BufReader::new(file);
    let mut raw_data = Vec::new();
    input
        .read_to_end(&mut raw_data)
        .map_err(|e| format!("Greška pri čitanju DSD toka: {}", e))?;

    if raw_data.is_empty() {
        return Err("FFmpeg je generirao praznu DSD datoteku.".to_string());
    }

    // FFmpeg dsd_msbf je MSB-first, dok DSF standard zahtijeva LSB-first
    for b in &mut raw_data {
        *b = b.reverse_bits();
    }

    let block_size: usize = 4096;
    let ch_count = channels.max(1) as usize;

    let bytes_per_channel = raw_data.len() / ch_count;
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
    out.write_all(&1u32.to_le_bytes()).map_err(|e| e.to_string())?; // Version 1
    out.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?; // Format ID 0 (DSD raw)
    out.write_all(&(if ch_count == 1 { 1u32 } else { 2u32 }).to_le_bytes())
        .map_err(|e| e.to_string())?;
    out.write_all(&(ch_count as u32).to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&sample_rate.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&1u32.to_le_bytes()).map_err(|e| e.to_string())?; // 1 bit per sample
    out.write_all(&sample_count.to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&(block_size as u32).to_le_bytes()).map_err(|e| e.to_string())?;
    out.write_all(&0u32.to_le_bytes()).map_err(|e| e.to_string())?;

    // 3. data Chunk
    out.write_all(b"data").map_err(|e| e.to_string())?;
    out.write_all(&(data_chunk_header_size + total_audio_data_size).to_le_bytes())
        .map_err(|e| e.to_string())?;

    for block_idx in 0..total_blocks {
        for ch in 0..ch_count {
            let mut block = vec![0u8; block_size];
            for i in 0..block_size {
                let sample_byte_idx = block_idx * block_size + i;
                if sample_byte_idx < bytes_per_channel {
                    let raw_idx = sample_byte_idx * ch_count + ch;
                    if raw_idx < raw_data.len() {
                        block[i] = raw_data[raw_idx];
                    }
                }
            }
            out.write_all(&block).map_err(|e| e.to_string())?;
        }
    }

    out.flush().map_err(|e| e.to_string())?;

    // Obriši privremenu .raw datoteku
    let _ = fs::remove_file(raw_dsd_path);

    Ok(())
}
