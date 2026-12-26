//! Content validation (`meteus content check`) replacing legacy `tools/validate_content.py`.

use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContentReport {
    pub checked_files: usize,
    pub maps_checked: usize,
    pub errors: Vec<String>,
}

/// Validates all JSON/TOML configs, Slime v13 map headers, and parkour world references under `content_dir`.
pub fn validate_content(content_dir: &Path) -> ContentReport {
    let mut report = ContentReport::default();
    if !content_dir.is_dir() {
        report
            .errors
            .push(format!("missing content dir: {}", content_dir.display()));
        return report;
    }

    // 1. Walk all .json files recursively.
    let mut json_files = Vec::new();
    collect_files(content_dir, "json", &mut json_files);
    json_files.sort();
    for path in json_files {
        report.checked_files += 1;
        match std::fs::read_to_string(&path) {
            Ok(text) => {
                if let Err(e) = serde_json::from_str::<serde_json::Value>(&text) {
                    report
                        .errors
                        .push(format!("{}: invalid JSON: {e}", path.display()));
                }
                if text.to_ascii_lowercase().contains("examplemc") {
                    report
                        .errors
                        .push(format!("{}: forbidden branding `examplemc`", path.display()));
                }
            }
            Err(e) => report.errors.push(format!("{}: read error: {e}", path.display())),
        }
    }

    // 2. Validate TOML localization bundles and check for forbidden strings / mojibake.
    let lang_dir = content_dir.join("lang");
    if lang_dir.is_dir() {
        let mut tomls = Vec::new();
        collect_files(&lang_dir, "toml", &mut tomls);
        report.checked_files += tomls.len();
        if let Err(e) = platform_ui::lang::Messages::load_dir(&lang_dir) {
            report.errors.push(format!("lang bundles: {e}"));
        }
        for p in tomls {
            if let Ok(text) = std::fs::read_to_string(&p)
                && text.to_ascii_lowercase().contains("examplemc")
            {
                report
                    .errors
                    .push(format!("{}: forbidden branding `examplemc`", p.display()));
            }
        }
    } else {
        report
            .errors
            .push(format!("missing lang directory: {}", lang_dir.display()));
    }

    // 3. Validate Slime v13 headers in content/maps/*.slime.
    let maps_dir = content_dir.join("maps");
    let mut map_names = std::collections::HashSet::new();
    if maps_dir.is_dir() {
        let mut slimes = Vec::new();
        collect_files(&maps_dir, "slime", &mut slimes);
        slimes.sort();
        for p in slimes {
            report.maps_checked += 1;
            report.checked_files += 1;
            if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                map_names.insert(stem.to_owned());
            }
            match std::fs::read(&p) {
                Ok(bytes) => {
                    if bytes.len() < 12 || bytes[0] != 0xB1 || bytes[1] != 0x0B || bytes[2] != 13 {
                        report.errors.push(format!(
                            "{}: invalid Slime v13 header (len={})",
                            p.display(),
                            bytes.len()
                        ));
                    }
                }
                Err(e) => report.errors.push(format!("{}: read error: {e}", p.display())),
            }
        }
    } else {
        report
            .errors
            .push(format!("missing maps directory: {}", maps_dir.display()));
    }

    // 4. Verify endless parkour areas reference existing maps.
    let endless = content_dir.join("parkour-endless.json");
    if endless.is_file()
        && let Ok(text) = std::fs::read_to_string(&endless)
        && let Ok(v) = serde_json::from_str::<serde_json::Value>(&text)
        && let Some(areas) = v["areas"].as_array()
    {
        for area in areas {
            if let Some(world) = area["world"].as_str()
                && !map_names.contains(world)
            {
                report
                    .errors
                    .push(format!("parkour-endless.json references missing world `{world}`"));
            }
        }
    }

    report
}

fn collect_files(dir: &Path, ext: &str, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_files(&p, ext, out);
        } else if p.extension().and_then(|e| e.to_str()) == Some(ext) {
            out.push(p);
        }
    }
}
