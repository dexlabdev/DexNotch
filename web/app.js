const VIEWS = {
  music: {
    title: "Spotify · Playing",
    wide: true,
    html: `
      <div class="sim-split">
        <div>
          <div style="font-weight:700;font-size:15px">Your Love</div>
          <div style="color:rgba(255,255,255,.55);font-size:12px;margin:2px 0 12px">JISOO · Spotify</div>
          <div style="display:flex;gap:14px;align-items:center;font-size:14px;opacity:.92">
            <span>☰</span><span>⏮</span><span style="font-size:18px">⏸</span><span>⏭</span><span>💬</span>
          </div>
        </div>
        <div>
          <div class="sim-lyr-dim">Touch my neck and I'll touch yours</div>
          <div class="sim-lyr-active">Look in my eyes, there's no disguise</div>
          <div class="sim-lyr-dim">The way you shine through every night</div>
        </div>
      </div>`
  },
  pomo: {
    title: "Pomodoro",
    wide: false,
    html: `
      <div class="sim-split">
        <div>
          <div style="color:rgba(255,255,255,.52);font-size:11px">Focus · 1 of 4</div>
          <div class="sim-pomo-time">25:00</div>
          <div style="font-size:12px"><strong>25 min</strong> <span style="color:#a78bfa">Ready</span></div>
        </div>
        <div>
          <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:14px">
            <span style="color:rgba(255,255,255,.52);font-size:11px">This round</span>
            <span class="sim-start-btn">Start</span>
          </div>
          <div style="display:flex;gap:8px;font-size:10px;color:rgba(255,255,255,.5)">
            <span>1</span><span>•</span><span>2</span><span>•</span><span>3</span><span>•</span><span>4</span><span>Long</span>
          </div>
        </div>
      </div>`
  },
  todo: {
    title: 'Todo <span style="color:#30c759">List</span>',
    wide: false,
    html: `
      <div class="sim-split">
        <div>
          <div style="font-size:32px;font-weight:800">2/3</div>
          <div style="color:rgba(255,255,255,.52);font-size:11px">Task Done Today</div>
        </div>
        <div style="display:grid;gap:7px;font-size:12px">
          <div style="background:rgba(48,199,89,.12);padding:6px 10px;border-radius:8px">✓ Plan release deploy</div>
          <div style="background:rgba(255,255,255,.06);padding:6px 10px;border-radius:8px">○ Sync OTA manifest · 18:00</div>
        </div>
      </div>`
  },
  notes: {
    title: "Notes",
    wide: false,
    html: `
      <div style="display:flex;gap:10px">
        <div style="flex:1;background:#191b22;border:1px solid rgba(250,204,21,.25);border-radius:10px;padding:10px">
          <div style="font-weight:600;font-size:12px;color:#facc15;margin-bottom:4px">★ Ideas</div>
          <div style="font-size:11.5px;color:rgba(255,255,255,.65)">Deploy DexNotch site to Vercel + push v0.1.1 OTA</div>
        </div>
        <div style="flex:1;background:#191b22;border:1px solid rgba(96,165,250,.25);border-radius:10px;padding:10px">
          <div style="font-weight:600;font-size:12px;color:#60a5fa;margin-bottom:4px">Checklist</div>
          <div style="font-size:11.5px;color:rgba(255,255,255,.65)">☑ Synced lyrics<br/>☑ Glowing status ring</div>
        </div>
      </div>`
  },
  ask: {
    title: "Ask DexNotch",
    wide: false,
    html: `
      <div style="background:#171922;border:1px solid rgba(168,85,247,.32);border-radius:12px;padding:10px 12px">
        <div style="font-size:12px;color:#c084fc;font-weight:600;margin-bottom:4px">✦ Gemini · Quick Answer</div>
        <div style="font-size:12.5px;color:rgba(255,255,255,.85);line-height:1.45">
          Press <strong>Ctrl + Alt + A</strong> anywhere to ask AI, translate text, or convert <code>100 usd to inr =</code> live.
        </div>
      </div>`
  }
};

const notchSim = document.getElementById("notch-sim");
const simTitle = document.getElementById("sim-title");
const simBody = document.getElementById("sim-body");
const bezel = document.getElementById("demo-bezel");

function setMode(mode) {
  document.querySelectorAll(".stage-tab").forEach((b) => b.classList.toggle("active", b.dataset.mode === mode));
  document.querySelectorAll(".dock-btn").forEach((b) => {
    const color = b.dataset.color || "#9b5de5";
    b.style.setProperty("--hov", color);
    b.classList.toggle("active", b.dataset.go === mode);
  });

  if (mode === "closed") {
    notchSim.className = "notch-shell mode-closed";
    return;
  }
  const view = VIEWS[mode] || VIEWS.pomo;
  notchSim.className = view.wide ? "notch-shell mode-open mode-music" : "notch-shell mode-open";
  simTitle.innerHTML = view.title;
  simBody.innerHTML = view.html;
}

document.querySelectorAll(".stage-tab, .dock-btn").forEach((btn) => {
  btn.addEventListener("mouseenter", () => {
    if (btn.classList.contains("dock-btn") && btn.dataset.color) {
      btn.style.setProperty("--hov", btn.dataset.color);
    }
  });
  btn.addEventListener("click", () => setMode(btn.dataset.mode || btn.dataset.go || "closed"));
});

document.querySelectorAll(".theme-chip").forEach((chip) => {
  chip.addEventListener("click", () => {
    document.querySelectorAll(".theme-chip").forEach((c) => c.classList.remove("active"));
    chip.classList.add("active");
    bezel.className = `desktop-bezel theme-${chip.dataset.theme}`;
  });
});

function updateClock() {
  const now = new Date();
  const hh = String(now.getHours()).padStart(2, "0");
  const mm = String(now.getMinutes()).padStart(2, "0");
  const el1 = document.getElementById("sim-clock");
  const el2 = document.getElementById("sim-open-clock");
  if (el1) el1.textContent = `${hh}:${mm}`;
  if (el2) el2.textContent = `${hh}:${mm}`;
}
updateClock();
setInterval(updateClock, 15000);
setMode("closed");

// Hydrate live version + download URL from /version.json
fetch("/version.json", { cache: "no-store" })
  .then((r) => (r.ok ? r.json() : null))
  .then((data) => {
    if (!data || !data.version) return;
    const v = `v${data.version.replace(/^v/i, "")}`;
    const hv = document.getElementById("hero-version");
    const ov = document.getElementById("ota-version");
    const notes = document.getElementById("ota-notes");
    if (hv) hv.textContent = `${v} · Open Source · All Pro Features Free`;
    if (ov) ov.textContent = v;
    if (notes && data.notes) notes.textContent = data.notes;
    if (data.download_url) {
      ["nav-download", "hero-download", "ota-download"].forEach((id) => {
        const a = document.getElementById(id);
        if (a) a.href = data.download_url;
      });
      const lbl = document.getElementById("hero-dl-label");
      if (lbl) lbl.textContent = `Download DexNotch ${v} (.exe)`;
    }
  })
  .catch(() => {});
