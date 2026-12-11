mod dsf_muxer;
use quick_xml::de::from_str;
use quick_xml::se::to_string;
use serde::{Deserialize, Serialize};
use std::env;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use tauri::{AppHandle, Emitter};
use walkdir::WalkDir;

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct EngineCapabilities {
    pub ffmpeg_found: bool,
    pub ffprobe_found: bool,
    pub mac_found: bool,
    pub ffmpeg_version: String,
    pub supports_dsd: bool,
    pub supports_truehd: bool,
    pub supports_mlp: bool,
    pub supports_xhe_aac: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AudioFileInfo {
    pub path: String,
    pub filename: String,
    pub format_summary: String,
    pub duration_sec: f64,
    pub duration_formatted: String,
    pub raw_metadata: String,
}
#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename = "AudioPreset")]
pub struct AudioPreset {
    #[serde(rename = "Name")]
    pub name: String,
    #[serde(rename = "Codec")]
    pub codec: String,
    #[serde(rename = "RateControl")]
    pub rate_control: String,
    #[serde(rename = "BitrateOrLevel")]
    pub bitrate_or_level: String,
    #[serde(rename = "SampleRate")]
    pub sample_rate: String,
    #[serde(rename = "Channels")]
    pub channels: String,
    #[serde(rename = "Container")]
    pub container: String,
    #[serde(rename = "EbuEnabled")]
    pub ebu_enabled: bool,
    #[serde(rename = "TargetLUFS")]
    pub target_lufs: String,
    #[serde(rename = "TruePeak")]
    pub true_peak: String,
    #[serde(rename = "LoudnessRange")]
    pub loudness_range: String,
    #[serde(rename = "TwoPass")]
    pub two_pass: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename = "AppConfig")]
pub struct AppConfig {
    #[serde(rename = "Language")]
    pub language: String,
    #[serde(rename = "Theme")]
    pub theme: String,
    #[serde(rename = "LastOutputDirectory")]
    pub last_output_directory: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            language: "hr".to_string(),
            theme: "dark-navy".to_string(),
            last_output_directory: "".to_string(),
        }
    }
}

#[derive(Serialize, Clone)]
struct ProgressPayload {
    file_index: usize,
    total_files: usize,
    current_percent: f64,
    total_percent: f64,
    status_text: String,
}

#[derive(Serialize, Clone)]
struct ConsolePayload {
    line: String,
}
fn get_app_dir() -> Result<PathBuf, String> {
    let mut path = env::current_exe().map_err(|e| e.to_string())?;
    path.pop();
    Ok(path)
}

fn get_tool_path(name: &str) -> Result<PathBuf, String> {
    let mut path = get_app_dir()?;
    #[cfg(target_os = "windows")]
    path.push(format!("{}.exe", name));
    #[cfg(not(target_os = "windows"))]
    path.push(name);
    Ok(path)
}

fn run_hidden_command(bin_path: &PathBuf, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(bin_path);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().map_err(|e| e.to_string())?;
    let mut combined = String::from_utf8_lossy(&output.stdout).to_string();
    if combined.trim().is_empty() {
        combined = String::from_utf8_lossy(&output.stderr).to_string();
    }
    Ok(combined)
}

fn run_hidden_stderr(bin_path: &PathBuf, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(bin_path);
    cmd.args(args);
    #[cfg(target_os = "windows")]
    cmd.creation_flags(CREATE_NO_WINDOW);

    let output = cmd.output().map_err(|e| e.to_string())?;
    Ok(String::from_utf8_lossy(&output.stderr).to_string())
}

fn is_audio_extension(path: &Path) -> bool {
    let audio_exts = [
        "mp3", "flac", "wav", "ogg", "oga", "opus", "m4a", "m4b", "aac", "wma",
        "ape", "wv", "tta", "dsf", "dff", "mlp", "thd", "mka", "aiff", "aif", "mp2",
    ];
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        return audio_exts.contains(&ext.to_lowercase().as_str());
    }
    false
}

fn format_duration(seconds: f64) -> String {
    let total_secs = seconds.round() as u64;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{:02}:{:02}", mins, secs)
}

fn extract_channels_from_summary(summary: &str) -> u32 {
    for part in summary.split('|') {
        let trimmed = part.trim();
        if let Some(num_str) = trimmed.strip_suffix("ch") {
            if let Ok(ch) = num_str.trim().parse::<u32>() {
                return ch.max(1);
            }
        }
    }
    2
}
fn parse_loudnorm_json(stderr_output: &str) -> Option<serde_json::Value> {
    let start = stderr_output.rfind('{')?;
    let end = stderr_output.rfind('}')?;
    if end > start {
        let json_slice = &stderr_output[start..=end];
        serde_json::from_str(json_slice).ok()
    } else {
        None
    }
}

#[tauri::command]
fn scan_environment() -> Result<EngineCapabilities, String> {
    let app_dir = get_app_dir()?;
    let _ = fs::create_dir_all(app_dir.join("presets"));
    let _ = fs::create_dir_all(app_dir.join("langs"));

    let ffmpeg_path = get_tool_path("ffmpeg")?;
    let ffprobe_path = get_tool_path("ffprobe")?;
    let mac_path = get_tool_path("mac")?;

    let ffmpeg_found = ffmpeg_path.exists();
    let ffprobe_found = ffprobe_path.exists();
    let mac_found = mac_path.exists();

    let mut ffmpeg_version = "Nije pronađen".to_string();
    let mut supports_dsd = false;
    let mut supports_truehd = false;
    let mut supports_mlp = false;
    let mut supports_xhe_aac = false;

    if ffmpeg_found {
        if let Ok(ver_out) = run_hidden_command(&ffmpeg_path, &["-version"]) {
            if let Some(first_line) = ver_out.lines().next() {
                ffmpeg_version = first_line
                    .split_whitespace()
                    .take(3)
                    .collect::<Vec<&str>>()
                    .join(" ");
            }
        }
        if let Ok(enc_out) = run_hidden_command(&ffmpeg_path, &["-encoders"]) {
            supports_dsd = enc_out.contains("dsd_msbf");
            supports_truehd = enc_out.contains("truehd");
            supports_mlp = enc_out.contains(" mlp ");
            supports_xhe_aac = enc_out.contains("xhe");
        }
    }

    Ok(EngineCapabilities {
        ffmpeg_found,
        ffprobe_found,
        mac_found,
        ffmpeg_version,
        supports_dsd,
        supports_truehd,
        supports_mlp,
        supports_xhe_aac,
    })
}
#[tauri::command]
fn probe_paths(paths: Vec<String>) -> Result<Vec<AudioFileInfo>, String> {
    let ffprobe_path = get_tool_path("ffprobe")?;
    if !ffprobe_path.exists() {
        return Err("ffprobe.exe nije pronađen pokraj aplikacije!".into());
    }

    let mut collected_files = Vec::new();

    for p_str in paths {
        let p = PathBuf::from(&p_str);
        if p.is_dir() {
            for entry in WalkDir::new(&p).into_iter().filter_map(|e| e.ok()) {
                if entry.path().is_file() && is_audio_extension(entry.path()) {
                    collected_files.push(entry.path().to_path_buf());
                }
            }
        } else if p.is_file() && is_audio_extension(&p) {
            collected_files.push(p);
        }
    }

    let mut results = Vec::new();

    for file_path in collected_files {
        let path_str = file_path.to_string_lossy().to_string();
        let filename = file_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        let json_out = run_hidden_command(
            &ffprobe_path,
            &["-v", "quiet", "-print_format", "json", "-show_format", "-show_streams", &path_str],
        )
        .unwrap_or_default();

        let mut duration_sec = 0.0;
        let mut codec_name = "AUDIO".to_string();
        let mut sample_rate = "".to_string();
        let mut channels = "".to_string();

        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&json_out) {
            if let Some(dur_str) = v["format"]["duration"].as_str() {
                duration_sec = dur_str.parse::<f64>().unwrap_or(0.0);
            }
            if let Some(streams) = v["streams"].as_array() {
                for s in streams {
                    if s["codec_type"] == "audio" {
                        codec_name = s["codec_name"].as_str().unwrap_or("audio").to_uppercase();
                        if let Some(sr) = s["sample_rate"].as_str() {
                            sample_rate = format!("{} Hz", sr);
                        }
                        if let Some(ch) = s["channels"].as_u64() {
                            channels = format!("{}ch", ch);
                        }
                        break;
                    }
                }
            }
        }

        let readable_out = run_hidden_command(&ffprobe_path, &["-hide_banner", &path_str])
            .unwrap_or_else(|_| "Nije moguće očitati metapodatke.".into());

        results.push(AudioFileInfo {
            path: path_str,
            filename,
            format_summary: format!("{} | {} | {}", codec_name, sample_rate, channels),
            duration_sec,
            duration_formatted: format_duration(duration_sec),
            raw_metadata: readable_out,
        });
    }

    Ok(results)
}
#[tauri::command]
async fn start_batch_encode(
    app: AppHandle,
    files: Vec<AudioFileInfo>,
    preset: AudioPreset,
    output_dir: String,
) -> Result<(), String> {
    let ffmpeg_path = get_tool_path("ffmpeg")?;
    let mac_path = get_tool_path("mac")?;

    if !ffmpeg_path.exists() {
        return Err("ffmpeg.exe nije pronađen pokraj FFAEnc.exe!".into());
    }

    let total_files = files.len();
    let total_duration_all: f64 = files.iter().map(|f| f.duration_sec.max(1.0)).sum();
    let mut completed_duration_so_far = 0.0;

    for (idx, file) in files.iter().enumerate() {
        let input_path = PathBuf::from(&file.path);
        let stem = input_path.file_stem().unwrap_or_default().to_string_lossy();

        let target_folder = if output_dir.trim().is_empty() {
            input_path.parent().unwrap_or_else(|| Path::new(".")).to_path_buf()
        } else {
            PathBuf::from(&output_dir)
        };

        let _ = fs::create_dir_all(&target_folder);
        let out_file = target_folder.join(format!("{}.{}", stem, preset.container));
        let out_path_str = out_file.to_string_lossy().to_string();

        let mut loudnorm_filter: Option<String> = None;
        if preset.ebu_enabled && preset.codec != "dsd" {
            if preset.two_pass {
                let _ = app.emit(
                    "encode-progress",
                    ProgressPayload {
                        file_index: idx + 1,
                        total_files,
                        current_percent: 0.0,
                        total_percent: (completed_duration_so_far / total_duration_all) * 100.0,
                        status_text: format!("EBU R128 Analiza (Pass 1/2): {}...", file.filename),
                    },
                );
                let _ = app.emit(
                    "console-log",
                    ConsolePayload {
                        line: format!("[EBU R128 Pass 1] Mjerim glasnoću za: {}", file.filename),
                    },
                );

                let pass1_filter = format!(
                    "loudnorm=I={}:TP={}:LRA={}:print_format=json",
                    preset.target_lufs, preset.true_peak, preset.loudness_range
                );
                let pass1_stderr = run_hidden_stderr(
                    &ffmpeg_path,
                    &["-hide_banner", "-nostats", "-i", &file.path, "-af", &pass1_filter, "-f", "null", "-"],
                )
                .unwrap_or_default();

                if let Some(json_vals) = parse_loudnorm_json(&pass1_stderr) {
                    let m_i = json_vals["input_i"].as_str().unwrap_or("-23.0");
                    let m_tp = json_vals["input_tp"].as_str().unwrap_or("-1.0");
                    let m_lra = json_vals["input_lra"].as_str().unwrap_or("7.0");
                    let m_thresh = json_vals["input_thresh"].as_str().unwrap_or("-33.0");
                    let offset = json_vals["target_offset"].as_str().unwrap_or("0.0");

                    loudnorm_filter = Some(format!(
                        "loudnorm=I={}:TP={}:LRA={}:measured_I={}:measured_TP={}:measured_LRA={}:measured_thresh={}:offset={}:linear=true",
                        preset.target_lufs, preset.true_peak, preset.loudness_range, m_i, m_tp, m_lra, m_thresh, offset
                    ));
                } else {
                    loudnorm_filter = Some(format!(
                        "loudnorm=I={}:TP={}:LRA={}",
                        preset.target_lufs, preset.true_peak, preset.loudness_range
                    ));
                }
            } else {
                loudnorm_filter = Some(format!(
                    "loudnorm=I={}:TP={}:LRA={}",
                    preset.target_lufs, preset.true_peak, preset.loudness_range
                ));
            }
        }
        let _ = app.emit(
            "encode-progress",
            ProgressPayload {
                file_index: idx + 1,
                total_files,
                current_percent: 0.0,
                total_percent: (completed_duration_so_far / total_duration_all) * 100.0,
                status_text: format!("Enkodiram ({}/{}): {} -> .{}", idx + 1, total_files, file.filename, preset.container),
            },
        );

        if preset.codec == "ape" {
            if !mac_path.exists() {
                return Err("mac.exe nije pronađen pokraj FFAEnc.exe za APE enkodiranje!".into());
            }
            let _ = app.emit(
                "console-log",
                ConsolePayload {
                    line: format!("[PIPE] Pokrećem FFmpeg -> mac.exe (-c{}) za {}", preset.bitrate_or_level, file.filename),
                },
            );

            let mut ff_args: Vec<String> = vec!["-y".into(), "-i".into(), file.path.clone()];
            if preset.sample_rate != "original" {
                ff_args.extend(["-ar".into(), preset.sample_rate.clone()]);
            }
            if preset.channels != "original" {
                ff_args.extend(["-ac".into(), preset.channels.clone()]);
            }
            if let Some(ref f) = loudnorm_filter {
                ff_args.extend(["-af".into(), f.clone()]);
            }
            ff_args.extend(["-f".into(), "wav".into(), "-".into()]);

            let mut ff_pipe = Command::new(&ffmpeg_path);
            ff_pipe.args(&ff_args).stdout(Stdio::piped()).stderr(Stdio::null());
            #[cfg(target_os = "windows")]
            ff_pipe.creation_flags(CREATE_NO_WINDOW);

            let mut ff_child = ff_pipe.spawn().map_err(|e| e.to_string())?;
            let ff_stdout = ff_child.stdout.take().ok_or("Greška pri otvaranju pipe-a za mac.exe")?;

            let mac_level = format!("-c{}", preset.bitrate_or_level);
            let mut mac_cmd = Command::new(&mac_path);
            mac_cmd
                .args(["-", &out_path_str, &mac_level])
                .stdin(Stdio::from(ff_stdout))
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            #[cfg(target_os = "windows")]
            mac_cmd.creation_flags(CREATE_NO_WINDOW);

            let mac_out = mac_cmd.output().map_err(|e| e.to_string())?;
            let _ = ff_child.wait();

            let mac_log = String::from_utf8_lossy(&mac_out.stderr).to_string();
            let _ = app.emit("console-log", ConsolePayload { line: mac_log });

            completed_duration_so_far += file.duration_sec.max(1.0);
            continue;
        }
        let mut args: Vec<String> = vec![
            "-y".into(),
            "-i".into(),
            file.path.clone(),
            "-progress".into(),
            "pipe:1".into(),
            "-nostats".into(),
        ];

        if preset.sample_rate != "original" && preset.codec != "dsd" {
            args.push("-ar".into());
            args.push(preset.sample_rate.clone());
        }
        if preset.channels != "original" {
            args.push("-ac".into());
            args.push(preset.channels.clone());
        }
        if let Some(ref f) = loudnorm_filter {
            args.push("-af".into());
            args.push(f.clone());
        }

        match preset.codec.as_str() {
            "mp3" => {
                args.extend(["-c:a".into(), "libmp3lame".into()]);
                if preset.rate_control == "vbr" {
                    args.extend(["-q:a".into(), preset.bitrate_or_level.replace('V', "")]);
                } else {
                    args.extend(["-b:a".into(), preset.bitrate_or_level.clone()]);
                }
            }
            "aac" => {
                args.extend(["-c:a".into(), "aac".into()]);
                if preset.rate_control == "vbr" {
                    args.extend(["-q:a".into(), preset.bitrate_or_level.clone()]);
                } else {
                    args.extend(["-b:a".into(), preset.bitrate_or_level.clone()]);
                }
            }
            "opus" => {
                args.extend(["-c:a".into(), "libopus".into(), "-b:a".into(), preset.bitrate_or_level.clone()]);
            }
            "vorbis" => {
                args.extend(["-c:a".into(), "libvorbis".into()]);
                if preset.rate_control == "vbr" {
                    args.extend(["-q:a".into(), preset.bitrate_or_level.clone()]);
                } else {
                    args.extend(["-b:a".into(), preset.bitrate_or_level.clone()]);
                }
            }
            "mp2" => {
                args.extend(["-c:a".into(), "mp2".into(), "-b:a".into(), preset.bitrate_or_level.clone()]);
            }
            "flac" => {
                args.extend(["-c:a".into(), "flac".into(), "-compression_level".into(), preset.bitrate_or_level.clone()]);
            }
            "wv" => {
                args.extend(["-c:a".into(), "wavpack".into(), "-compression_level".into(), preset.bitrate_or_level.clone()]);
            }
            "alac" => args.extend(["-c:a".into(), "alac".into()]),
            "tta" => args.extend(["-c:a".into(), "tta".into()]),
            "wav" => {
                let pcm_fmt = match preset.bitrate_or_level.as_str() {
                    "24-bit" => "pcm_s24le",
                    "32-bit" => "pcm_f32le",
                    _ => "pcm_s16le",
                };
                args.extend(["-c:a".into(), pcm_fmt.into()]);
            }
            "mlp" | "truehd" => {
                let enc_name = if preset.codec == "truehd" { "truehd" } else { "mlp" };
                let sample_fmt = if preset.bitrate_or_level == "16-bit" { "s16" } else { "s32" };
                args.extend(["-strict".into(), "-2".into(), "-c:a".into(), enc_name.into(), "-sample_fmt".into(), sample_fmt.into()]);
            }
            "dsd" => {
                let pcm_oversample_rate = match preset.bitrate_or_level.as_str() {
                    "DSD128" => "705600",
                    "DSD256" => "1411200",
                    _ => "352800",
                };
                args.extend(["-c:a".into(), "pcm_f32le".into(), "-ar".into(), pcm_oversample_rate.into()]);
            }
            _ => {}
        }
        let is_dsd_codec = preset.codec == "dsd";
        let temp_raw_path = format!("{}.tmp.pcm", out_path_str);

        if is_dsd_codec {
            args.extend(["-map".into(), "0:a".into(), "-f".into(), "f32le".into()]);
            args.push(temp_raw_path.clone());
                } else {
            let supports_cover = matches!(
                preset.container.as_str(),
                "mp3" | "flac" | "mka" | "ogg" | "opus" | "m4a"
            );

            if supports_cover {
                args.extend([
                    "-map".into(),
                    "0".into(),
                    "-map_metadata".into(),
                    "0".into(),
                    "-c:v".into(),
                    "copy".into(),
                ]);
            } else {
                args.extend([
                    "-map".into(),
                    "0:a".into(),
                    "-map_metadata".into(),
                    "0".into(),
                ]);
            }
            args.push(out_path_str.clone());
        }


        let _ = app.emit("console-log", ConsolePayload { line: format!("> ffmpeg {}", args.join(" ")) });

        let mut cmd = Command::new(&ffmpeg_path);
        cmd.args(&args).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(target_os = "windows")]
        cmd.creation_flags(CREATE_NO_WINDOW);

        let mut child = cmd.spawn().map_err(|e| e.to_string())?;

        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            let file_dur = file.duration_sec.max(0.1);
            for line in reader.lines().flatten() {
                if let Some(us_str) = line.strip_prefix("out_time_us=") {
                    if let Ok(us) = us_str.trim().parse::<f64>() {
                        let current_sec = us / 1_000_000.0;
                        let pct = ((current_sec / file_dur) * 100.0).clamp(0.0, 100.0);
                        let total_pct = (((completed_duration_so_far + current_sec.min(file_dur)) / total_duration_all) * 100.0).clamp(0.0, 100.0);

                        let _ = app.emit(
                            "encode-progress",
                            ProgressPayload {
                                file_index: idx + 1,
                                total_files,
                                current_percent: pct,
                                total_percent: total_pct,
                                status_text: format!("Enkodiram ({}/{}): {} — {:.1}%", idx + 1, total_files, file.filename, pct),
                            },
                        );
                    }
                }
            }
        }

        if let Some(stderr) = child.stderr.take() {
            let err_reader = BufReader::new(stderr);
            for line in err_reader.lines().flatten() {
                let _ = app.emit("console-log", ConsolePayload { line });
            }
        }

        let status = child.wait().map_err(|e| e.to_string())?;

        if is_dsd_codec && status.success() {
            let _ = app.emit(
                "console-log",
                ConsolePayload {
                    line: format!("[DSF Sigma-Delta] Moduliram PCM u 1-bitni DSF: {}", out_path_str),
                },
            );

            let dsd_rate: u32 = match preset.bitrate_or_level.as_str() {
                "DSD128" => 5_644_800,
                "DSD256" => 11_289_600,
                _ => 2_822_400,
            };

            let target_channels: u32 = if preset.channels == "original" {
                extract_channels_from_summary(&file.format_summary)
            } else {
                preset.channels.parse::<u32>().unwrap_or(2)
            };

            dsf_muxer::pcm_f32_to_dsf(
                Path::new(&temp_raw_path),
                Path::new(&out_path_str),
                dsd_rate,
                target_channels,
            )?;
        }

        completed_duration_so_far += file.duration_sec.max(1.0);
    }
    let _ = app.emit(
        "encode-progress",
        ProgressPayload {
            file_index: total_files,
            total_files,
            current_percent: 100.0,
            total_percent: 100.0,
            status_text: "Završeno! Sve datoteke su uspješno enkodirane.".into(),
        },
    );

    Ok(())
}

#[tauri::command]
fn load_config() -> Result<AppConfig, String> {
    let config_path = get_app_dir()?.join("config.xml");
    if !config_path.exists() {
        let default_cfg = AppConfig::default();
        save_config(default_cfg.clone())?;
        return Ok(default_cfg);
    }
    let xml_content = fs::read_to_string(config_path).map_err(|e| e.to_string())?;
    let cfg: AppConfig = from_str(&xml_content).unwrap_or_default();
    Ok(cfg)
}

#[tauri::command]
fn save_config(config: AppConfig) -> Result<(), String> {
    let config_path = get_app_dir()?.join("config.xml");
    let xml_string = to_string(&config).map_err(|e| e.to_string())?;
    let full_xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{}", xml_string);
    fs::write(config_path, full_xml).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_preset_xml(preset: AudioPreset) -> Result<(), String> {
    let presets_dir = get_app_dir()?.join("presets");
    fs::create_dir_all(&presets_dir).map_err(|e| e.to_string())?;
    let safe_name = preset.name.replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "_");
    let file_path = presets_dir.join(format!("{}.xml", safe_name));
    let xml_string = to_string(&preset).map_err(|e| e.to_string())?;
    let full_xml = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{}", xml_string);
    fs::write(file_path, full_xml).map_err(|e| e.to_string())
}

#[tauri::command]
fn list_presets() -> Result<Vec<AudioPreset>, String> {
    let presets_dir = get_app_dir()?.join("presets");
    let mut presets = Vec::new();
    if let Ok(entries) = fs::read_dir(presets_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("xml") {
                if let Ok(content) = fs::read_to_string(&path) {
                    if let Ok(parsed) = from_str::<AudioPreset>(&content) {
                        presets.push(parsed);
                    }
                }
            }
        }
    }
    Ok(presets)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .invoke_handler(tauri::generate_handler![
            scan_environment,
            probe_paths,
            start_batch_encode,
            load_config,
            save_config,
            save_preset_xml,
            list_presets
        ])
        .run(tauri::generate_context!())
        .expect("Greška pri pokretanju Tauri aplikacije");
}
