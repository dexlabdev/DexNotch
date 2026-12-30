use std::sync::{Arc, Mutex};
use windows::Win32::System::SystemInformation::GetLocalTime;
use crate::config::AiProvider;
use crate::fx::{try_eval_currency, try_eval_quick, FxRates};
use crate::json::{self, escape_str};
use crate::system::{http_get, http_post_json, load_secret, save_secret};

#[derive(Debug, Clone)]
pub struct ParsedAiTodo {
    pub title: String,
    pub date: String,
    pub time: String,
}

#[derive(Debug, Clone, Default)]
pub struct AskState {
    pub has_key: bool,
    pub loading: bool,
    pub prompt: String,
    pub answer: String,
    pub error: Option<String>,
    pub todos: Vec<ParsedAiTodo>,
    pub detected_lang: String,
    pub translated: String,
}

impl AskState {
    pub fn refresh_key_status(&mut self) {
        self.has_key = load_secret("ai_key").map(|k| !k.trim().is_empty()).unwrap_or(false);
    }
}

pub fn save_and_verify_key(
    state: Arc<Mutex<AskState>>,
    provider: AiProvider,
    key: String,
    openai_base: String,
    openai_model: String,
) {
    let key = key.trim().to_string();
    if key.len() < 8 {
        if let Ok(mut st) = state.lock() {
            st.error = Some("That doesn't look like an API key. Copy the key only, then paste.".into());
        }
        return;
    }
    if let Err(e) = save_secret("ai_key", &key) {
        if let Ok(mut st) = state.lock() {
            st.error = Some(format!("Couldn't save the key: {}", e));
        }
        return;
    }
    {
        let Ok(mut st) = state.lock() else { return };
        st.has_key = true;
        st.loading = true;
        st.error = None;
    }
    std::thread::spawn(move || {
        let res = match provider {
            AiProvider::Gemini => test_gemini_key(&key),
            AiProvider::OpenAiCompat => test_openai_key(&key, &openai_base, &openai_model),
        };
        if let Ok(mut st) = state.lock() {
            st.loading = false;
            match res {
                Ok(msg) => {
                    st.answer = msg;
                    st.error = None;
                }
                Err(e) => {
                    st.error = Some(e);
                }
            }
        }
    });
}

fn test_gemini_key(key: &str) -> Result<String, String> {
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent?key={}",
        key
    );
    let body = r#"{"contents":[{"role":"user","parts":[{"text":"hi"}]}],"generationConfig":{"maxOutputTokens":8}}"#;
    let (code, resp) = http_post_json(&url, body, &[])?;
    if code == 200 {
        return Ok("Connected to Gemini!".into());
    }
    // Try Vertex AI style
    let vurl = format!(
        "https://aiplatform.googleapis.com/v1/publishers/google/models/gemini-2.5-flash:generateContent?key={}",
        key
    );
    if let Ok((200, _)) = http_post_json(&vurl, body, &[]) {
        return Ok("Connected to Vertex AI!".into());
    }
    Err(friendly_gemini_err(code, &resp))
}

fn test_openai_key(key: &str, base: &str, model: &str) -> Result<String, String> {
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let auth = format!("Bearer {}", key);
    let body = format!(
        r#"{{"model":"{}","messages":[{{"role":"user","content":"hi"}}],"max_tokens":8}}"#,
        escape_str(model)
    );
    let (code, _) = http_post_json(&url, &body, &[("Authorization", &auth)])?;
    if code == 200 {
        Ok(format!("Connected ({})", model))
    } else {
        Err(format!("API returned HTTP {}", code))
    }
}

pub fn ask_submit(
    state: Arc<Mutex<AskState>>,
    fx: Arc<Mutex<FxRates>>,
    provider: AiProvider,
    openai_base: String,
    openai_model: String,
    prompt: String,
) {
    let q = prompt.trim().to_string();
    if q.is_empty() {
        return;
    }

    // Instant offline math & currency if ending with '=' or pure quick calc
    if q.ends_with('=') {
        if let Some(res) = try_eval_quick(&q) {
            if let Ok(mut st) = state.lock() {
                st.prompt = q;
                st.answer = res;
                st.todos.clear();
                st.error = None;
                st.loading = false;
            }
            return;
        }
        if let Ok(fx_guard) = fx.lock() {
            if let Some(res) = try_eval_currency(&q, &fx_guard) {
                if let Ok(mut st) = state.lock() {
                    st.prompt = q;
                    st.answer = res;
                    st.todos.clear();
                    st.error = None;
                    st.loading = false;
                }
                return;
            }
        }
    }

    let Some(key) = load_secret("ai_key") else {
        if let Ok(mut st) = state.lock() {
            st.has_key = false;
            st.error = Some("Connect an AI key in Settings to ask questions.".into());
        }
        return;
    };

    {
        let Ok(mut st) = state.lock() else { return };
        st.prompt = q.clone();
        st.loading = true;
        st.error = None;
        st.answer.clear();
        st.todos.clear();
    }

    let rates_ctx = fx
        .lock()
        .map(|g| {
            let idr = g.rates_usd.get("IDR").copied().unwrap_or(0.0);
            if idr > 0.0 {
                format!("1 USD = {:.0} IDR (from {}, {})", idr, g.source, g.age_label())
            } else {
                String::new()
            }
        })
        .unwrap_or_default();

    std::thread::spawn(move || {
        let sys = build_ask_system_prompt(&rates_ctx);
        let res = call_ai(provider, &key, &openai_base, &openai_model, &sys, &q, 512);
        if let Ok(mut st) = state.lock() {
            st.loading = false;
            match res {
                Ok(text) => {
                    if let Some(rest) = text.trim().strip_prefix("DEX_TODO") {
                        let todos = parse_todo_json(rest.trim());
                        if !todos.is_empty() {
                            st.todos = todos;
                            st.answer = format!("Prepared {} task(s). Click Add to To-do.", st.todos.len());
                        } else {
                            st.answer = text;
                        }
                    } else {
                        st.answer = text;
                    }
                }
                Err(e) => st.error = Some(e),
            }
        }
    });
}

pub fn call_ai(
    provider: AiProvider,
    key: &str,
    openai_base: &str,
    openai_model: &str,
    system_prompt: &str,
    user_prompt: &str,
    max_tokens: u32,
) -> Result<String, String> {
    match provider {
        AiProvider::Gemini => call_gemini_fallback(key, system_prompt, user_prompt, max_tokens),
        AiProvider::OpenAiCompat => {
            call_openai_compat(key, openai_base, openai_model, system_prompt, user_prompt, max_tokens)
        }
    }
}

fn call_gemini_fallback(
    key: &str,
    system_prompt: &str,
    user_prompt: &str,
    max_tokens: u32,
) -> Result<String, String> {
    let models = [
        "gemini-2.5-flash",
        "gemini-flash-latest",
        "gemini-2.5-flash-lite",
        "gemini-2.0-flash",
    ];
    let body = format!(
        r#"{{"systemInstruction":{{"parts":[{{"text":"{}"}}]}},"contents":[{{"role":"user","parts":[{{"text":"{}"}}]}}],"generationConfig":{{"maxOutputTokens":{}}}}}"#,
        escape_str(system_prompt),
        escape_str(user_prompt),
        max_tokens
    );

    let mut last_err = String::from("Ask AI is unavailable right now.");
    for model in models {
        let url = format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent?key={}",
            model, key
        );
        match http_post_json(&url, &body, &[]) {
            Ok((200, resp)) => {
                if let Some(txt) = extract_gemini_text(&resp) {
                    return Ok(txt);
                }
                last_err = "AI didn't return an answer. Try asking another way.".into();
            }
            Ok((429 | 503, resp)) => {
                last_err = friendly_gemini_err(429, &resp);
                continue;
            }
            Ok((404, _)) => continue,
            Ok((code, resp)) => {
                last_err = friendly_gemini_err(code, &resp);
                break;
            }
            Err(_) => {
                last_err = "You're offline or Gemini can't be reached from this network.".into();
                break;
            }
        }
    }
    Err(last_err)
}

fn call_openai_compat(
    key: &str,
    base: &str,
    model: &str,
    system_prompt: &str,
    user_prompt: &str,
    max_tokens: u32,
) -> Result<String, String> {
    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
    let auth = format!("Bearer {}", key);
    let body = format!(
        r#"{{"model":"{}","messages":[{{"role":"system","content":"{}"}},{{"role":"user","content":"{}"}}],"max_tokens":{}}}"#,
        escape_str(model),
        escape_str(system_prompt),
        escape_str(user_prompt),
        max_tokens
    );
    let (code, resp) = http_post_json(&url, &body, &[("Authorization", &auth)])?;
    if code == 200 {
        let val = json::parse(&resp)?;
        if let Some(txt) = val
            .get("choices")
            .and_then(|c| c.as_array())
            .and_then(|a| a.first())
            .and_then(|x| x.get("message"))
            .and_then(|m| m.get_str("content"))
        {
            return Ok(txt.trim().to_string());
        }
        Err("Empty AI response".into())
    } else {
        Err(format!("AI HTTP {}", code))
    }
}

fn extract_gemini_text(resp: &str) -> Option<String> {
    let val = json::parse(resp).ok()?;
    let parts = val
        .get("candidates")?
        .as_array()?
        .first()?
        .get("content")?
        .get("parts")?
        .as_array()?;
    let mut out = String::new();
    for p in parts {
        if let Some(t) = p.get_str("text") {
            out.push_str(t);
        }
    }
    let trimmed = out.trim().to_string();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn friendly_gemini_err(code: u16, body: &str) -> String {
    let low = body.to_ascii_lowercase();
    if low.contains("location") || low.contains("not supported") {
        "The Gemini API isn't available in your region yet.".into()
    } else if low.contains("service_disabled") || low.contains("not enabled") {
        "The Gemini API isn't turned on for this key.".into()
    } else if code == 400 || code == 401 || code == 403 {
        "That key can't use Gemini. Make a free key in Google AI Studio (aistudio.google.com).".into()
    } else if code == 429 {
        "You've reached Gemini's limit for now. Try again in a little while.".into()
    } else {
        format!("Gemini error (HTTP {}). Try again.", code)
    }
}

fn build_ask_system_prompt(rates_ctx: &str) -> String {
    let st = unsafe { GetLocalTime() };
    let today = format!("{:04}-{:02}-{:02} {:02}:{:02}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute);
    let mut s = format!(
        "You are DexNotch AI, a friendly assistant living in the notch at the top of a Windows screen. \
        Today is {}. Answer clearly and briefly (under 120 words unless asked for more), in the same language the user writes in. \
        Use plain text: no markdown bold/headings, no tables. Simple '- ' lists are fine. ",
        today
    );
    if !rates_ctx.is_empty() {
        s.push_str(&format!("Latest exchange rates: {}. ", rates_ctx));
    }
    s.push_str(
        "If the user clearly asks to remind them, add a task/to-do, or schedule something, reply with ONLY one line: \
        DEX_TODO followed by a JSON array (max 3) of objects {\"title\":\"short task\",\"date\":\"YYYY-MM-DD or daily or empty\",\"time\":\"HH:MM or empty\"}."
    );
    s
}

fn parse_todo_json(raw: &str) -> Vec<ParsedAiTodo> {
    let mut out = Vec::new();
    let Ok(val) = json::parse(raw) else { return out };
    let Some(arr) = val.as_array() else { return out };
    for item in arr.iter().take(3) {
        let title = item.get_str("title").unwrap_or("").trim().to_string();
        if title.is_empty() {
            continue;
        }
        out.push(ParsedAiTodo {
            title,
            date: item.get_str("date").unwrap_or("").to_string(),
            time: item.get_str("time").unwrap_or("").to_string(),
        });
    }
    out
}

#[allow(dead_code)]
fn _unused_http_get() {
    let _ = http_get;
}
