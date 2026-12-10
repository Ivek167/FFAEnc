import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { open, save } from "@tauri-apps/plugin-dialog";
import { writeTextFile } from "@tauri-apps/plugin-fs";

interface EngineCapabilities {
  ffmpeg_found: boolean;
  ffprobe_found: boolean;
  mac_found: boolean;
  ffmpeg_version: string;
  supports_dsd: boolean;
  supports_truehd: boolean;
  supports_mlp: boolean;
  supports_xhe_aac: boolean;
}

interface AudioFileInfo {
  path: string;
  filename: string;
  format_summary: string;
  duration_sec: number;
  duration_formatted: string;
  raw_metadata: string;
}

interface AudioPreset {
  Name: string;
  Codec: string;
  RateControl: string;
  BitrateOrLevel: string;
  SampleRate: string;
  Channels: string;
  Container: string;
  EbuEnabled: boolean;
  TargetLUFS: string;
  TruePeak: string;
  LoudnessRange: string;
  TwoPass: boolean;
}

interface AppConfig {
  Language: string;
  Theme: string;
  LastOutputDirectory: string;
}

const I18N: Record<string, Record<string, string>> = {
  hr: {
    add_files: "+ Datoteke", add_folder: "+ Mapa", clear_list: "Očisti listu",
    preset_label: "Preset:", save_preset: "Save As (XML)...", save_log: "Spremi Log",
    queue_header: "Popis datoteka (Queue)", col_file: "Datoteka", col_format: "Format / Info",
    col_duration: "Trajanje", col_status: "Status", settings_header: "Postavke enkodiranja",
    lbl_codec: "Codec:", lbl_mode: "Način rada:", lbl_samplerate: "Sample Rate:",
    lbl_channels: "Kanali:", lbl_container: "Kontejner:", lbl_ebu: "EBU R128 Normalizacija",
    btn_encode: "POKRENI ENKODIRANJE", tab_meta: "FFprobe Metapodaci",
    tab_console: "FFmpeg / MAC Konzola (Live)", lbl_current: "Trenutno:", lbl_total: "Ukupno:"
  },
  en: {
    add_files: "+ Files", add_folder: "+ Folder", clear_list: "Clear List",
    preset_label: "Preset:", save_preset: "Save As (XML)...", save_log: "Save Log",
    queue_header: "File Queue", col_file: "File", col_format: "Format / Info",
    col_duration: "Duration", col_status: "Status", settings_header: "Encoding Settings",
    lbl_codec: "Codec:", lbl_mode: "Rate Mode:", lbl_samplerate: "Sample Rate:",
    lbl_channels: "Channels:", lbl_container: "Container:", lbl_ebu: "EBU R128 Normalization",
    btn_encode: "START ENCODING", tab_meta: "FFprobe Metadata",
    tab_console: "FFmpeg / MAC Console (Live)", lbl_current: "Current:", lbl_total: "Total:"
  },
  sl: {
    add_files: "+ Datoteke", add_folder: "+ Mapa", clear_list: "Počisti seznam",
    preset_label: "Prednastavitev:", save_preset: "Shrani kot (XML)...", save_log: "Shrani dnevnik",
    queue_header: "Čakalna vrsta", col_file: "Datoteka", col_format: "Format / Info",
    col_duration: "Trajanje", col_status: "Status", settings_header: "Nastavitve kodiranja",
    lbl_codec: "Kodek:", lbl_mode: "Način:", lbl_samplerate: "Frekvenca:",
    lbl_channels: "Kanali:", lbl_container: "Vsebnik:", lbl_ebu: "EBU R128 Normalizacija",
    btn_encode: "ZAČNI KODIRANJE", tab_meta: "FFprobe Metapodatki",
    tab_console: "FFmpeg / MAC Konzola (V živo)", lbl_current: "Trenutno:", lbl_total: "Skupaj:"
  },
  pl: {
    add_files: "+ Pliki", add_folder: "+ Folder", clear_list: "Wyczyść listę",
    preset_label: "Profil:", save_preset: "Zapisz jako (XML)...", save_log: "Zapisz log",
    queue_header: "Kolejka plików", col_file: "Plik", col_format: "Format / Info",
    col_duration: "Czas", col_status: "Status", settings_header: "Ustawienia kodowania",
    lbl_codec: "Kodek:", lbl_mode: "Tryb:", lbl_samplerate: "Próbkowanie:",
    lbl_channels: "Kanały:", lbl_container: "Kontener:", lbl_ebu: "Normalizacja EBU R128",
    btn_encode: "ROZPOCZNIJ KODOWANIE", tab_meta: "Metadane FFprobe",
    tab_console: "Konsola FFmpeg / MAC", lbl_current: "Bieżący:", lbl_total: "Łącznie:"
  },
  de: {
    add_files: "+ Dateien", add_folder: "+ Ordner", clear_list: "Liste leeren",
    preset_label: "Vorlage:", save_preset: "Speichern unter (XML)...", save_log: "Log speichern",
    queue_header: "Dateiliste (Warteschlange)", col_file: "Datei", col_format: "Format / Info",
    col_duration: "Dauer", col_status: "Status", settings_header: "Kodierungseinstellungen",
    lbl_codec: "Codec:", lbl_mode: "Modus:", lbl_samplerate: "Abtastrate:",
    lbl_channels: "Kanäle:", lbl_container: "Container:", lbl_ebu: "EBU R128 Normalisierung",
    btn_encode: "KODIERUNG STARTEN", tab_meta: "FFprobe Metadaten",
    tab_console: "FFmpeg / MAC Konsole (Live)", lbl_current: "Aktuell:", lbl_total: "Gesamt:"
  }
};

Object.assign(I18N, {
  it: {
    add_files: "+ File", add_folder: "+ Cartella", clear_list: "Svuota lista",
    preset_label: "Preset:", save_preset: "Salva con nome (XML)...", save_log: "Salva Log",
    queue_header: "Coda file", col_file: "File", col_format: "Formato / Info",
    col_duration: "Durata", col_status: "Stato", settings_header: "Impostazioni codifica",
    lbl_codec: "Codec:", lbl_mode: "Modalità:", lbl_samplerate: "Campionamento:",
    lbl_channels: "Canali:", lbl_container: "Contenitore:", lbl_ebu: "Normalizzazione EBU R128",
    btn_encode: "AVVIA CODIFICA", tab_meta: "Metadati FFprobe",
    tab_console: "Console FFmpeg / MAC", lbl_current: "Corrente:", lbl_total: "Totale:"
  },
  fr: {
    add_files: "+ Fichiers", add_folder: "+ Dossier", clear_list: "Vider la liste",
    preset_label: "Préréglage :", save_preset: "Enregistrer sous (XML)...", save_log: "Enregistrer log",
    queue_header: "File d'attente", col_file: "Fichier", col_format: "Format / Info",
    col_duration: "Durée", col_status: "Statut", settings_header: "Paramètres d'encodage",
    lbl_codec: "Codec :", lbl_mode: "Mode :", lbl_samplerate: "Échantillonnage :",
    lbl_channels: "Canaux :", lbl_container: "Conteneur :", lbl_ebu: "Normalisation EBU R128",
    btn_encode: "DÉMARRER L'ENCODAGE", tab_meta: "Métadonnées FFprobe",
    tab_console: "Console FFmpeg / MAC", lbl_current: "Actuel :", lbl_total: "Total :"
  },
  es: {
    add_files: "+ Archivos", add_folder: "+ Carpeta", clear_list: "Limpiar lista",
    preset_label: "Preajuste:", save_preset: "Guardar como (XML)...", save_log: "Guardar registro",
    queue_header: "Cola de archivos", col_file: "Archivo", col_format: "Formato / Info",
    col_duration: "Duración", col_status: "Estado", settings_header: "Ajustes de codificación",
    lbl_codec: "Códec:", lbl_mode: "Modo:", lbl_samplerate: "Muestreo:",
    lbl_channels: "Canales:", lbl_container: "Contenedor:", lbl_ebu: "Normalización EBU R128",
    btn_encode: "INICIAR CODIFICACIÓN", tab_meta: "Metadatos FFprobe",
    tab_console: "Consola FFmpeg / MAC", lbl_current: "Actual:", lbl_total: "Total:"
  },
  cs: {
    add_files: "+ Soubory", add_folder: "+ Složka", clear_list: "Vymazat seznam",
    preset_label: "Předvolba:", save_preset: "Uložit jako (XML)...", save_log: "Uložit log",
    queue_header: "Fronta souborů", col_file: "Soubor", col_format: "Formát / Info",
    col_duration: "Délka", col_status: "Stav", settings_header: "Nastavení kódování",
    lbl_codec: "Kodek:", lbl_mode: "Režim:", lbl_samplerate: "Vzorkování:",
    lbl_channels: "Kanály:", lbl_container: "Kontejner:", lbl_ebu: "Normalizace EBU R128",
    btn_encode: "SPUSTIT KÓDOVÁNÍ", tab_meta: "Metadata FFprobe",
    tab_console: "Konzole FFmpeg / MAC", lbl_current: "Aktuální:", lbl_total: "Celkem:"
  },
  sk: {
    add_files: "+ Súbory", add_folder: "+ Priečinok", clear_list: "Vymazať zoznam",
    preset_label: "Predvoľba:", save_preset: "Uložiť ako (XML)...", save_log: "Uložiť log",
    queue_header: "Poradie súborov", col_file: "Súbor", col_format: "Formát / Info",
    col_duration: "Trvanie", col_status: "Stav", settings_header: "Nastavenia kódovania",
    lbl_codec: "Kodek:", lbl_mode: "Režim:", lbl_samplerate: "Vzorkovanie:",
    lbl_channels: "Kanály:", lbl_container: "Kontajner:", lbl_ebu: "Normalizácia EBU R128",
    btn_encode: "SPUSTIŤ KÓDOVANIE", tab_meta: "Metadáta FFprobe",
    tab_console: "Konzola FFmpeg / MAC", lbl_current: "Aktuálne:", lbl_total: "Celkovo:"
  }
});

let fileQueue: AudioFileInfo[] = [];
let loadedPresets: AudioPreset[] = [];
let currentConfig: AppConfig = { Language: "hr", Theme: "dark-navy", LastOutputDirectory: "" };

const CODEC_RULES: Record<string, any> = {
  mp3: {
    hasMode: true,
    cbr: ["320k", "256k", "224k", "192k", "160k", "128k", "96k"],
    vbr: ["V0", "V1", "V2", "V3", "V4", "V5"],
    containers: ["mp3", "mka"]
  },
  aac: {
    hasMode: true,
    cbr: ["320k", "256k", "192k", "160k", "128k", "96k"],
    vbr: ["5", "4", "3", "2", "1"],
    containers: ["m4a", "aac", "mka"]
  },
  opus: {
    hasMode: false,
    label: "Bitrate:",
    options: ["320k", "256k", "192k", "160k", "128k", "96k", "64k"],
    containers: ["opus", "ogg", "mka"]
  },
  vorbis: {
    hasMode: true,
    cbr: ["320k", "256k", "192k", "160k", "128k", "96k"],
    vbr: ["10", "9", "8", "7", "6", "5", "4", "3"],
    containers: ["ogg", "mka"]
  },
  mp2: {
    hasMode: false,
    label: "Bitrate:",
    options: ["384k", "320k", "256k", "224k", "192k", "128k"],
    containers: ["mp2", "mka"]
  },
  flac: {
    hasMode: false,
    label: "Kompresija (0-12):",
    options: ["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"],
    defaultVal: "8",
    containers: ["flac", "mka"]
  },
  wv: {
    hasMode: false,
    label: "Kompresija (1-8):",
    options: ["1", "2", "3", "4", "5", "6", "7", "8"],
    defaultVal: "4",
    containers: ["wv", "mka"]
  },
  alac: { hasMode: false, label: "Profil:", options: ["Lossless"], containers: ["m4a", "mka"] },
  tta: { hasMode: false, label: "Profil:", options: ["Lossless"], containers: ["tta", "mka"] },
  wav: { hasMode: false, label: "Bit Depth:", options: ["16-bit", "24-bit", "32-bit"], containers: ["wav", "mka"] },
  mlp: { hasMode: false, label: "Bit Depth:", options: ["24-bit", "16-bit"], containers: ["mka", "mlp"] },
  truehd: { hasMode: false, label: "Bit Depth:", options: ["24-bit", "16-bit"], containers: ["mka", "thd"] },
  dsd: { hasMode: false, label: "DSD Razina:", options: ["DSD64", "DSD128", "DSD256"], containers: ["dsf", "mka"] },
  ape: {
    hasMode: false,
    label: "MAC Kompresija:",
    options: ["1000", "2000", "3000", "4000", "5000"],
    defaultVal: "3000",
    containers: ["ape"]
  }
};

function applyLanguage(lang: string) {
  const dict = I18N[lang] || I18N["hr"];
  document.documentElement.lang = lang;
  document.querySelectorAll<HTMLElement>("[data-i18n]").forEach((el) => {
    const key = el.getAttribute("data-i18n");
    if (key && dict[key]) {
      el.textContent = dict[key];
    }
  });
}

function updateCodecOptions() {
  const codec = (document.getElementById("codec-select") as HTMLSelectElement).value;
  const rule = CODEC_RULES[codec];
  const modeRow = document.getElementById("rate-mode-row")!;
  const qualityLabel = document.getElementById("quality-label")!;
  const qualitySelect = document.getElementById("quality-select") as HTMLSelectElement;
  const containerSelect = document.getElementById("container-select") as HTMLSelectElement;
  const samplerateSelect = document.getElementById("samplerate-select") as HTMLSelectElement;

  qualitySelect.innerHTML = "";
  containerSelect.innerHTML = "";

  if (rule.hasMode) {
    modeRow.style.display = "flex";
    const mode = (document.querySelector('input[name="rate-mode"]:checked') as HTMLInputElement).value;
    qualityLabel.textContent = mode === "cbr" ? "Bitrate:" : "VBR Kvaliteta:";
    const list = mode === "cbr" ? rule.cbr : rule.vbr;
    list.forEach((opt: string) => {
      const o = document.createElement("option");
      o.value = opt;
      o.textContent = opt;
      qualitySelect.appendChild(o);
    });
  } else {
    modeRow.style.display = "none";
    qualityLabel.textContent = rule.label;
    rule.options.forEach((opt: string) => {
      const o = document.createElement("option");
      o.value = opt;
      o.textContent = opt;
      if (rule.defaultVal === opt) o.selected = true;
      qualitySelect.appendChild(o);
    });
  }

  rule.containers.forEach((cont: string) => {
    const o = document.createElement("option");
    o.value = cont;
    o.textContent = `.${cont.toUpperCase()}${cont === "mka" ? " (Matroska Audio + Tags)" : ""}`;
    containerSelect.appendChild(o);
  });

  samplerateSelect.disabled = codec === "dsd";
}

function renderQueue() {
  const tbody = document.getElementById("queue-body")!;
  tbody.innerHTML = "";

  fileQueue.forEach((file, index) => {
    const tr = document.createElement("tr");
    tr.innerHTML = `
      <td>${file.filename}</td>
      <td>${file.format_summary}</td>
      <td>${file.duration_formatted}</td>
      <td id="status-cell-${index}">Čeka</td>
    `;
    tr.addEventListener("click", () => {
      document.getElementById("metadata-view")!.textContent = file.raw_metadata;
      document.querySelector('[data-tab="tab-metadata"]')?.dispatchEvent(new Event("click"));
    });
    tbody.appendChild(tr);
  });
}

async function addPathsToQueue(paths: string[]) {
  if (!paths || paths.length === 0) return;
  document.getElementById("status-message")!.textContent = "Analiziram audio datoteke putem ffprobe...";
  try {
    const probed: AudioFileInfo[] = await invoke("probe_paths", { paths });
    fileQueue.push(...probed);
    renderQueue();
    document.getElementById("status-message")!.textContent = `Dodano ${probed.length} datoteka na popis.`;
  } catch (err) {
    alert("Greška pri analizi: " + err);
  }
}

async function refreshPresetsDropdown() {
  try {
    loadedPresets = await invoke("list_presets");
    const sel = document.getElementById("preset-select") as HTMLSelectElement;
    sel.innerHTML = '<option value="">-- Odaberi XML predložak --</option>';
    loadedPresets.forEach((p, i) => {
      const o = document.createElement("option");
      o.value = i.toString();
      o.textContent = `${p.Name} (${p.Codec.toUpperCase()} -> .${p.Container})`;
      sel.appendChild(o);
    });
  } catch (e) {
    console.error(e);
  }
}

window.addEventListener("DOMContentLoaded", async () => {
  try {
    currentConfig = await invoke("load_config");
    document.documentElement.setAttribute("data-theme", currentConfig.Theme);
    (document.getElementById("theme-select") as HTMLSelectElement).value = currentConfig.Theme;
    (document.getElementById("lang-select") as HTMLSelectElement).value = currentConfig.Language;
    (document.getElementById("output-dir") as HTMLInputElement).value = currentConfig.LastOutputDirectory;
    applyLanguage(currentConfig.Language);
  } catch (e) {
    console.error("Config error:", e);
  }

  try {
    const caps: EngineCapabilities = await invoke("scan_environment");
    const badge = document.getElementById("engine-badge")!;
    if (!caps.ffmpeg_found) {
      badge.textContent = "UPOZORENJE: ffmpeg.exe nije pronađen!";
      badge.style.color = "#ef4444";
    } else {
      badge.textContent = `${caps.ffmpeg_version} | MAC: ${caps.mac_found ? "DA" : "NE"}`;
      badge.style.color = "#10b981";
    }
    if (caps.mac_found) {
      const apeOpt = document.getElementById("opt-ape") as HTMLOptionElement;
      apeOpt.disabled = false;
      apeOpt.textContent = "APE (Monkey's Audio - mac.exe)";
    }
  } catch (e) {
    console.error(e);
  }

  updateCodecOptions();
  await refreshPresetsDropdown();

  // Drag-and-Drop podrška za datoteke i mape
  try {
    await getCurrentWebview().onDragDropEvent(async (event) => {
      if (event.payload.type === "drop") {
        await addPathsToQueue(event.payload.paths);
      }
    });
  } catch (e) {
    console.error("DragDrop listener error:", e);
  }

  document.getElementById("codec-select")!.addEventListener("change", updateCodecOptions);
  document.querySelectorAll('input[name="rate-mode"]').forEach((r) => {
    r.addEventListener("change", updateCodecOptions);
  });

  document.getElementById("ebu-enabled")!.addEventListener("change", (e) => {
    const checked = (e.target as HTMLInputElement).checked;
    document.getElementById("ebu-params")!.classList.toggle("disabled-box", !checked);
  });

  document.querySelectorAll(".tab-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".tab-btn").forEach((b) => b.classList.remove("active"));
      document.querySelectorAll(".tab-content").forEach((c) => c.classList.remove("active"));
      btn.classList.add("active");
      const target = btn.getAttribute("data-tab")!;
      document.getElementById(target)!.classList.add("active");
    });
  });

  document.getElementById("theme-select")!.addEventListener("change", async (e) => {
    currentConfig.Theme = (e.target as HTMLSelectElement).value;
    document.documentElement.setAttribute("data-theme", currentConfig.Theme);
    await invoke("save_config", { config: currentConfig });
  });

  document.getElementById("lang-select")!.addEventListener("change", async (e) => {
    currentConfig.Language = (e.target as HTMLSelectElement).value;
    applyLanguage(currentConfig.Language);
    await invoke("save_config", { config: currentConfig });
  });

  document.getElementById("btn-add-files")!.addEventListener("click", async () => {
    const selected = await open({ multiple: true, directory: false });
    if (selected) {
      const paths = Array.isArray(selected) ? selected : [selected];
      await addPathsToQueue(paths);
    }
  });

  document.getElementById("btn-add-folder")!.addEventListener("click", async () => {
    const selected = await open({ multiple: false, directory: true });
    if (selected && typeof selected === "string") {
      await addPathsToQueue([selected]);
    }
  });

  document.getElementById("btn-clear-queue")!.addEventListener("click", () => {
    fileQueue = [];
    renderQueue();
    document.getElementById("metadata-view")!.textContent = "Popis je očišćen.";
  });

  document.getElementById("btn-browse-out")!.addEventListener("click", async () => {
    const selected = await open({ multiple: false, directory: true });
    if (selected && typeof selected === "string") {
      (document.getElementById("output-dir") as HTMLInputElement).value = selected;
      currentConfig.LastOutputDirectory = selected;
      await invoke("save_config", { config: currentConfig });
    }
  });

  document.getElementById("btn-save-preset")!.addEventListener("click", async () => {
    const name = prompt("Unesi naziv XML predloška (npr. Arhiva FLAC ili Master DSD128):");
    if (!name || !name.trim()) return;

    const preset: AudioPreset = {
      Name: name.trim(),
      Codec: (document.getElementById("codec-select") as HTMLSelectElement).value,
      RateControl: (document.querySelector('input[name="rate-mode"]:checked') as HTMLInputElement).value,
      BitrateOrLevel: (document.getElementById("quality-select") as HTMLSelectElement).value,
      SampleRate: (document.getElementById("samplerate-select") as HTMLSelectElement).value,
      Channels: (document.getElementById("channels-select") as HTMLSelectElement).value,
      Container: (document.getElementById("container-select") as HTMLSelectElement).value,
      EbuEnabled: (document.getElementById("ebu-enabled") as HTMLInputElement).checked,
      TargetLUFS: (document.getElementById("ebu-lufs") as HTMLInputElement).value,
      TruePeak: (document.getElementById("ebu-tp") as HTMLInputElement).value,
      LoudnessRange: (document.getElementById("ebu-lra") as HTMLInputElement).value,
      TwoPass: (document.getElementById("ebu-twopass") as HTMLInputElement).checked,
    };

    await invoke("save_preset_xml", { preset });
    await refreshPresetsDropdown();
    alert(`Predložak '${preset.Name}.xml' je spremljen u mapu presets/!`);
  });

  document.getElementById("preset-select")!.addEventListener("change", (e) => {
    const idxStr = (e.target as HTMLSelectElement).value;
    if (idxStr === "") return;
    const p = loadedPresets[parseInt(idxStr)];
    if (!p) return;

    (document.getElementById("codec-select") as HTMLSelectElement).value = p.Codec;
    const radio = document.querySelector(`input[name="rate-mode"][value="${p.RateControl}"]`) as HTMLInputElement;
    if (radio) radio.checked = true;
    updateCodecOptions();

    (document.getElementById("quality-select") as HTMLSelectElement).value = p.BitrateOrLevel;
    (document.getElementById("samplerate-select") as HTMLSelectElement).value = p.SampleRate;
    (document.getElementById("channels-select") as HTMLSelectElement).value = p.Channels;
    (document.getElementById("container-select") as HTMLSelectElement).value = p.Container;
    (document.getElementById("ebu-enabled") as HTMLInputElement).checked = p.EbuEnabled;
    document.getElementById("ebu-params")!.classList.toggle("disabled-box", !p.EbuEnabled);
    (document.getElementById("ebu-lufs") as HTMLInputElement).value = p.TargetLUFS;
    (document.getElementById("ebu-tp") as HTMLInputElement).value = p.TruePeak;
    (document.getElementById("ebu-lra") as HTMLInputElement).value = p.LoudnessRange;
    (document.getElementById("ebu-twopass") as HTMLInputElement).checked = p.TwoPass;
  });

  document.getElementById("btn-save-log")!.addEventListener("click", async () => {
    const logText = document.getElementById("console-view")!.textContent || "";
    const filePath = await save({ defaultPath: "FFAEnc_Log.txt" });
    if (filePath) {
      await writeTextFile(filePath, logText);
    }
  });

  await listen<any>("encode-progress", (event) => {
    const p = event.payload;
    document.getElementById("status-message")!.textContent = p.status_text;
    document.getElementById("current-meter-fill")!.style.width = `${p.current_percent}%`;
    document.getElementById("current-pct")!.textContent = `${Math.round(p.current_percent)}%`;
    document.getElementById("total-meter-fill")!.style.width = `${p.total_percent}%`;
    document.getElementById("total-pct")!.textContent = `${Math.round(p.total_percent)}%`;

    const statusCell = document.getElementById(`status-cell-${p.file_index - 1}`);
    if (statusCell) {
      statusCell.textContent = p.current_percent >= 99.9 ? "Gotovo" : `${Math.round(p.current_percent)}%`;
    }
  });

  await listen<any>("console-log", (event) => {
    const consoleEl = document.getElementById("console-view")!;
    consoleEl.textContent += `\n${event.payload.line}`;
    consoleEl.parentElement!.scrollTop = consoleEl.parentElement!.scrollHeight;
  });

  document.getElementById("btn-start-encode")!.addEventListener("click", async () => {
    if (fileQueue.length === 0) {
      alert("Dodaj barem jednu audio datoteku na popis!");
      return;
    }

    const consoleEl = document.getElementById("console-view")!;
    consoleEl.textContent = "--- Pokrećem seriju enkodiranja ---";
    document.querySelector('[data-tab="tab-console"]')?.dispatchEvent(new Event("click"));

    const preset: AudioPreset = {
      Name: "Temp",
      Codec: (document.getElementById("codec-select") as HTMLSelectElement).value,
      RateControl: (document.querySelector('input[name="rate-mode"]:checked') as HTMLInputElement).value,
      BitrateOrLevel: (document.getElementById("quality-select") as HTMLSelectElement).value,
      SampleRate: (document.getElementById("samplerate-select") as HTMLSelectElement).value,
      Channels: (document.getElementById("channels-select") as HTMLSelectElement).value,
      Container: (document.getElementById("container-select") as HTMLSelectElement).value,
      EbuEnabled: (document.getElementById("ebu-enabled") as HTMLInputElement).checked,
      TargetLUFS: (document.getElementById("ebu-lufs") as HTMLInputElement).value,
      TruePeak: (document.getElementById("ebu-tp") as HTMLInputElement).value,
      LoudnessRange: (document.getElementById("ebu-lra") as HTMLInputElement).value,
      TwoPass: (document.getElementById("ebu-twopass") as HTMLInputElement).checked,
    };

    const outputDir = (document.getElementById("output-dir") as HTMLInputElement).value;

    try {
      await invoke("start_batch_encode", { files: fileQueue, preset, outputDir });
    } catch (err) {
      alert("Greška tijekom enkodiranja: " + err);
    }
  });
});

