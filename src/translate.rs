use std::sync::{Arc, Mutex};
use crate::ask::{call_ai, AskState};
use crate::config::AiProvider;
use crate::system::load_secret;

pub const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("id", "Indonesian"),
    ("ms", "Malay"),
    ("jv", "Javanese"),
    ("su", "Sundanese"),
    ("ar", "Arabic"),
    ("zh-CN", "Chinese (Simplified)"),
    ("zh-TW", "Chinese (Traditional)"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("th", "Thai"),
    ("vi", "Vietnamese"),
    ("tl", "Filipino"),
    ("hi", "Hindi"),
    ("bn", "Bengali"),
    ("ur", "Urdu"),
    ("fa", "Persian"),
    ("tr", "Turkish"),
    ("ru", "Russian"),
    ("uk", "Ukrainian"),
    ("fr", "French"),
    ("de", "German"),
    ("es", "Spanish"),
    ("pt", "Portuguese"),
    ("it", "Italian"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("sv", "Swedish"),
];

pub fn lang_name(code: &str) -> &'static str {
    if code == "auto" {
        return "Auto-detect";
    }
    LANGUAGES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, n)| *n)
        .unwrap_or("English")
}

pub fn translate_async(
    state: Arc<Mutex<AskState>>,
    provider: AiProvider,
    openai_base: String,
    openai_model: String,
    text: String,
    from: String,
    to: String,
) {
    let text = text.trim().to_string();
    if text.is_empty() {
        return;
    }
    let Some(key) = load_secret("ai_key") else {
        if let Ok(mut st) = state.lock() {
            st.error = Some("Translate needs an AI key. Connect one in Settings.".into());
        }
        return;
    };
    {
        let Ok(mut st) = state.lock() else { return };
        st.loading = true;
        st.error = None;
        st.translated.clear();
    }
    let to_name = lang_name(&to);
    let from_name = lang_name(&from);
    let sys = if from == "auto" {
        format!(
            "You are a translation engine. Detect the language and translate the user's text into {}. \
            Reply in exactly this format:\nline 1: <Source Language> -> {}\nline 2: ---\nthen only the translation.",
            to_name, to_name
        )
    } else {
        format!(
            "You are a translation engine. Translate the user's text from {} into {}. \
            Reply in exactly this format:\nline 1: {} -> {}\nline 2: ---\nthen only the translation.",
            from_name, to_name, from_name, to_name
        )
    };

    std::thread::spawn(move || {
        let res = call_ai(provider, &key, &openai_base, &openai_model, &sys, &text, 512);
        if let Ok(mut st) = state.lock() {
            st.loading = false;
            match res {
                Ok(out) => {
                    if let Some((hdr, rest)) = out.split_once("\n---\n") {
                        st.detected_lang = hdr.trim().to_string();
                        st.translated = rest.trim().to_string();
                    } else {
                        st.translated = out.trim().to_string();
                    }
                }
                Err(e) => st.error = Some(e),
            }
        }
    });
}
