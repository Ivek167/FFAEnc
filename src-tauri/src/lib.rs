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
        if preset.ebu_enabled {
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
                let dsd_rate = match preset.bitrate_or_level.as_str() {
                    "DSD128" => "5644800",
                    "DSD256" => "11289600",
                    _ => "2822400",
                };
                args.extend(["-c:a".into(), "dsd_msbf".into(), "-ar".into(), dsd_rate.into()]);
            }
            _ => {}
        }
        if preset.container != "mlp" && preset.container != "thd" {
            args.extend(["-map".into(), "0".into(), "-map_metadata".into(), "0".into()]);
            if preset.container == "mka" || preset.container == "mp3" || preset.container == "flac" {
                args.extend(["-c:v".into(), "copy".into()]);
            }
        }

        args.push(out_path_str);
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

        let _ = child.wait();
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
