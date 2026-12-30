//! Local writing tools. No page overlay, event tap, clipboard access or cloud requests.
mod correction;
#[cfg(target_os = "macos")]
mod macos;

use harper_core::{
    linting::{LintGroup, Suggestion},
    spell::FstDictionary,
    Dialect, Document,
};
use serde::Serialize;
use specta::Type;
use std::{
    io::Write,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Mutex,
    },
};
use tauri::Manager;

static ENABLED: AtomicBool = AtomicBool::new(true);
static CORRECTIONS: AtomicU32 = AtomicU32::new(0);
static UNDO: AtomicBool = AtomicBool::new(false);
static SPEECH: Mutex<Option<Child>> = Mutex::new(None);
pub const LOCAL_ONLY: bool = true;

#[derive(Serialize, Type)]
pub struct WritingStatus {
    pub enabled: bool,
    accessibility: bool,
    corrections: u32,
    supported: bool,
}
#[derive(Serialize, Type)]
pub struct WritingIssue {
    start: u32,
    end: u32,
    kind: String,
    message: String,
    original: String,
    suggestions: Vec<String>,
}

pub fn start(app: tauri::AppHandle) {
    if let Ok(path) = app.path().app_config_dir() {
        if let Ok(text) = std::fs::read_to_string(path.join("autocorrect-enabled")) {
            ENABLED.store(text.trim() != "false", Ordering::Relaxed);
        }
    }
    #[cfg(target_os = "macos")]
    std::thread::spawn(move || macos::run(app));
}

#[tauri::command]
#[specta::specta]
pub fn writing_status() -> WritingStatus {
    WritingStatus {
        enabled: ENABLED.load(Ordering::Relaxed),
        accessibility: trusted(),
        corrections: CORRECTIONS.load(Ordering::Relaxed),
        supported: cfg!(target_os = "macos"),
    }
}
fn trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        macos::trusted()
    }
    #[cfg(not(target_os = "macos"))]
    {
        false
    }
}
#[tauri::command]
#[specta::specta]
pub fn set_autocorrect(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    let path = app.path().app_config_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    std::fs::write(path.join("autocorrect-enabled"), enabled.to_string())
        .map_err(|e| e.to_string())?;
    ENABLED.store(enabled, Ordering::Relaxed);
    Ok(())
}
#[tauri::command]
#[specta::specta]
pub fn undo_autocorrect() {
    UNDO.store(true, Ordering::Relaxed);
}

fn lint(text: &str) -> Vec<WritingIssue> {
    let doc = Document::new_plain_english_curated(text);
    let mut group = LintGroup::new_curated(FstDictionary::curated(), Dialect::American);
    let mut result = Vec::new();
    for (_, lints) in group.organized_lints(&doc) {
        for item in lints {
            let original = doc.get_span_content_str(&item.span).to_owned();
            let suggestions = item
                .suggestions
                .into_iter()
                .map(|s| match s {
                    Suggestion::ReplaceWith(chars) => chars.into_iter().collect(),
                    Suggestion::Remove => String::new(),
                    Suggestion::InsertAfter(chars) => {
                        format!("{}{}", original, chars.into_iter().collect::<String>())
                    }
                })
                .collect();
            // UTF-16 offsets match JavaScript string slicing, including emoji.
            let chars: Vec<char> = text.chars().collect();
            result.push(WritingIssue {
                start: chars[..item.span.start]
                    .iter()
                    .map(|c| c.len_utf16() as u32)
                    .sum(),
                end: chars[..item.span.end]
                    .iter()
                    .map(|c| c.len_utf16() as u32)
                    .sum(),
                kind: item.lint_kind.to_string(),
                message: item.message,
                original,
                suggestions,
            });
        }
    }
    result.sort_by_key(|i| i.start);
    result
}
#[tauri::command]
#[specta::specta]
pub async fn check_writing(text: String) -> Result<Vec<WritingIssue>, String> {
    if text.len() > 100_000 {
        return Err("Check up to 100,000 characters at a time.".into());
    }
    tauri::async_runtime::spawn_blocking(move || lint(&text))
        .await
        .map_err(|e| e.to_string())
}
#[tauri::command]
#[specta::specta]
pub fn speech_voices() -> Result<Vec<String>, String> {
    if !cfg!(target_os = "macos") {
        return Err("Local speech is available on macOS.".into());
    }
    let output = Command::new("/usr/bin/say")
        .args(["-v", "?"])
        .output()
        .map_err(|e| e.to_string())?;
    if !output.status.success() {
        return Err("Unable to list installed voices.".into());
    }
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let (name, _) = line.split_once("   ")?;
            Some(name.trim().to_owned())
        })
        .collect())
}
#[tauri::command]
#[specta::specta]
pub fn speak_text(text: String, voice: Option<String>) -> Result<(), String> {
    if !cfg!(target_os = "macos") {
        return Err("Local speech is available on macOS.".into());
    }
    if text.trim().is_empty() || text.len() > 100_000 {
        return Err("Enter text to read, up to 100,000 characters.".into());
    }
    stop_speaking()?;
    let mut command = Command::new("/usr/bin/say");
    if let Some(voice) = voice.filter(|v| !v.is_empty()) {
        if !speech_voices()?.contains(&voice) {
            return Err("Choose an installed voice.".into());
        }
        command.args(["-v", &voice]);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(text.as_bytes())
            .map_err(|e| e.to_string())?;
    }
    *SPEECH.lock().map_err(|e| e.to_string())? = Some(child);
    Ok(())
}
#[tauri::command]
#[specta::specta]
pub fn stop_speaking() -> Result<(), String> {
    if let Some(mut child) = SPEECH.lock().map_err(|e| e.to_string())?.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
    Ok(())
}
#[tauri::command]
#[specta::specta]
pub fn open_writing_accessibility() -> Result<(), String> {
    Command::new("/usr/bin/open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn()
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grammar_and_spelling_stay_local_and_return_utf16_ranges() {
        let text = "🙂 This is a example. I recieved teh package.";
        let issues = lint(text);
        assert!(issues
            .iter()
            .any(|i| i.suggestions.contains(&"an".to_owned())));
        let typo = issues
            .iter()
            .find(|i| i.original == "recieved")
            .expect("spelling issue");
        let utf16: Vec<u16> = text.encode_utf16().collect();
        assert_eq!(
            String::from_utf16(&utf16[typo.start as usize..typo.end as usize]).unwrap(),
            "recieved"
        );
        assert!(typo.suggestions.contains(&"received".to_owned()));
        assert!(lint("This is an example. I received the package.").is_empty());
    }
}
