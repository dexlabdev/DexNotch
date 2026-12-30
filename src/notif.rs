use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds};

#[derive(Debug, Clone)]
pub struct NotifItem {
    pub id: u32,
    pub app: String,
    pub title: String,
    pub body: String,
    pub time_str: String,
    pub received_at: Instant,
}

#[derive(Debug, Default)]
pub struct NotifState {
    pub items: Vec<NotifItem>,
    pub latest_pill: Option<NotifItem>,
    pub pill_until: Option<Instant>,
    pub listener_ok: bool,
    pub status_msg: String,
}

impl NotifState {
    pub fn clear(&mut self) {
        self.items.clear();
        self.latest_pill = None;
        self.pill_until = None;
    }

    pub fn active_pill(&self) -> Option<&NotifItem> {
        if let (Some(item), Some(until)) = (&self.latest_pill, self.pill_until) {
            if Instant::now() < until {
                return Some(item);
            }
        }
        None
    }
}

pub fn spawn_notif_watcher(state: Arc<Mutex<NotifState>>) {
    std::thread::spawn(move || {
        let Ok(listener) = UserNotificationListener::Current() else {
            if let Ok(mut st) = state.lock() {
                st.status_msg = "Unavailable".into();
            }
            return;
        };
        let access = listener
            .RequestAccessAsync()
            .and_then(|op| op.get())
            .unwrap_or(UserNotificationListenerAccessStatus::Denied);
        if access != UserNotificationListenerAccessStatus::Allowed {
            if let Ok(mut st) = state.lock() {
                st.listener_ok = false;
                st.status_msg = "Notification access off".into();
            }
            return;
        }
        if let Ok(mut st) = state.lock() {
            st.listener_ok = true;
            st.status_msg = "Listening".into();
        }

        let mut seen: HashSet<u32> = HashSet::new();
        let mut first_pass = true;

        loop {
            if let Ok(list) = listener
                .GetNotificationsAsync(NotificationKinds::Toast)
                .and_then(|op| op.get())
            {
                let count = list.Size().unwrap_or(0);
                for i in 0..count {
                    let Ok(n) = list.GetAt(i) else { continue };
                    let id = n.Id().unwrap_or(0);
                    if seen.contains(&id) {
                        continue;
                    }
                    seen.insert(id);

                    let app = n
                        .AppInfo()
                        .and_then(|a| a.DisplayInfo())
                        .and_then(|d| d.DisplayName())
                        .map(|h| h.to_string_lossy())
                        .unwrap_or_else(|_| "App".into());

                    let mut title = String::new();
                    let mut body = String::new();

                    if let Ok(visual) = n.Notification().and_then(|x| x.Visual()) {
                        if let Ok(template) = KnownNotificationBindings::ToastGeneric() {
                            if let Ok(binding) = visual.GetBinding(&template) {
                                if let Ok(texts) = binding.GetTextElements() {
                                    let tcount = texts.Size().unwrap_or(0);
                                    if tcount >= 1 {
                                        if let Ok(el) = texts.GetAt(0) {
                                            title = el.Text().map(|h| h.to_string_lossy()).unwrap_or_default();
                                        }
                                    }
                                    if tcount >= 2 {
                                        let mut parts = Vec::new();
                                        for j in 1..tcount {
                                            if let Ok(el) = texts.GetAt(j) {
                                                let s = el.Text().map(|h| h.to_string_lossy()).unwrap_or_default();
                                                if !s.trim().is_empty() {
                                                    parts.push(s);
                                                }
                                            }
                                        }
                                        body = parts.join(" ");
                                    }
                                }
                            }
                        }
                    }

                    if title.is_empty() && body.is_empty() {
                        continue;
                    }

                    let now_str = local_hhmm();
                    let item = NotifItem {
                        id,
                        app,
                        title,
                        body,
                        time_str: now_str,
                        received_at: Instant::now(),
                    };

                    if let Ok(mut st) = state.lock() {
                        st.items.insert(0, item.clone());
                        if st.items.len() > 50 {
                            st.items.truncate(50);
                        }
                        if !first_pass {
                            st.latest_pill = Some(item);
                            st.pill_until = Some(Instant::now() + Duration::from_secs(5));
                        }
                    }
                }
                first_pass = false;
            }
            std::thread::sleep(Duration::from_millis(1200));
        }
    });
}

pub fn local_hhmm() -> String {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", st.wHour, st.wMinute)
}
