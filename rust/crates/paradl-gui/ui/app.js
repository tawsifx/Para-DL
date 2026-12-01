(() => {
  let tasks = [];
  let telemetry = {};
  let historyEntries = [];
  let currentFilter = "all";
  let selectedId = null;

  const tbody = document.getElementById("transfer-tbody");
  const emptyState = document.getElementById("empty-state");
  const searchInput = document.getElementById("search-input");
  const sseStatus = document.getElementById("sse-status");

  const btnResume = document.getElementById("btn-resume");
  const btnPause = document.getElementById("btn-pause");
  const btnOpen = document.getElementById("btn-open");
  const btnDelete = document.getElementById("btn-delete");
  const btnClear = document.getElementById("btn-clear");

  const inspTitle = document.getElementById("insp-title");
  const inspMeta = document.getElementById("insp-meta");
  const inspChannels = document.getElementById("insp-channels");
  const inspWd = document.getElementById("insp-wd");
  const inspCycles = document.getElementById("insp-cycles");
  const inspPath = document.getElementById("insp-path");

  // Build 16 channel cells
  const chCells = [];
  for (let i = 0; i < 16; i++) {
    const cell = document.createElement("div");
    cell.className = "ch-cell";
    inspChannels.appendChild(cell);
    chCells.push(cell);
  }

  function fmtBytes(n) {
    if (n == null || n < 0) return "—";
    if (n < 1024) return `${n} B`;
    if (n < 1048576) return `${(n / 1024).toFixed(1)} KB`;
    if (n < 1073741824) return `${(n / 1048576).toFixed(2)} MB`;
    return `${(n / 1073741824).toFixed(2)} GB`;
  }

  function fmtSpeed(bps) {
    if (!bps || bps <= 0) return "—";
    return `${fmtBytes(bps)}/s`;
  }

  function inferCategory(item) {
    const t = `${item.filename || ""} ${item.target || ""} ${item.target_type || ""}`.toLowerCase();
    if (t.includes("hf:") || t.includes("huggingface") || t.endsWith(".gguf") || t.endsWith(".safetensors")) return "cat:models";
    if (t.includes("yt") || t.includes("youtube") || /\.(mp4|mkv|webm|mp3|m4a|flac|wav)\b/.test(t)) return "cat:media";
    if (/\.(zip|tar\.gz|tgz|7z|rar|xz|gz)\b/.test(t)) return "cat:compressed";
    if (/\.(pdf|docx?|xlsx?|pptx?|txt|md|csv)\b/.test(t)) return "cat:documents";
    if (t.includes("pip:") || t.includes("brew:") || t.includes("github") || /\.(dmg|pkg|exe|msi|deb|rpm|appimage)\b/.test(t)) return "cat:programs";
    return "other";
  }

  function displayName(item) {
    if (item.filename) return item.filename;
    try {
      const u = new URL(item.target);
      const seg = u.pathname.split("/").filter(Boolean).pop();
      return seg || item.target;
    } catch {
      return item.target;
    }
  }

  function updateCounts() {
    document.getElementById("cnt-all").textContent = tasks.length;
    document.getElementById("cnt-active").textContent = tasks.filter((t) => t.status === "running" || t.status === "queued").length;
    document.getElementById("cnt-paused").textContent = tasks.filter((t) => t.status === "paused").length;
    document.getElementById("cnt-completed").textContent = tasks.filter((t) => t.status === "completed").length;
    document.getElementById("cnt-failed").textContent = tasks.filter((t) => t.status === "failed").length;
    document.getElementById("cnt-history").textContent = historyEntries.length;
  }

  function updateButtons() {
    const sel = tasks.find((t) => t.id === selectedId);
    const isHistory = currentFilter === "history";
    btnResume.disabled = isHistory || !sel || (sel.status !== "paused" && sel.status !== "failed");
    btnPause.disabled = isHistory || !sel || (sel.status !== "running" && sel.status !== "queued");
    btnOpen.disabled = isHistory || !sel;
    btnDelete.disabled = isHistory || !sel;
  }

  function updateInspector() {
    const sel = tasks.find((t) => t.id === selectedId);
    if (!sel) {
      inspTitle.textContent = "Select a transfer to inspect 16-channel & watchdog telemetry";
      inspMeta.textContent = "";
      inspWd.textContent = "—";
      inspCycles.textContent = "0";
      inspPath.textContent = "—";
      chCells.forEach((c) => { c.className = "ch-cell"; });
      return;
    }
    const tel = telemetry[sel.id] || {};
    const activeCh = sel.status === "running" ? (tel.active_connections || sel.connections || 16) : 0;
    const cycling = tel.watchdog_state && tel.watchdog_state.includes("pause_unpause");
    inspTitle.textContent = displayName(sel);
    inspMeta.textContent = `${sel.target_type} · ${sel.connections} ch`;
    inspWd.textContent = tel.watchdog_state || sel.status;
    inspCycles.textContent = String(tel.watchdog_cycles || 0);
    inspPath.textContent = sel.file_path || sel.out_dir || "—";
    chCells.forEach((c, idx) => {
      if (idx < activeCh) {
        c.className = cycling ? "ch-cell cycling" : "ch-cell active";
      } else {
        c.className = "ch-cell";
      }
    });
  }

  function renderTable() {
    const q = searchInput.value.trim().toLowerCase();
    let rows = [];
    if (currentFilter === "history") {
      rows = historyEntries.map((h) => ({
        id: `hist-${h.id || h.target}`,
        target: h.target,
        target_type: h.target_type || "direct",
        filename: h.file_path ? h.file_path.split(/[\\/]/).pop() : h.target,
        bytes_downloaded: h.bytes_downloaded || 0,
        total_bytes: h.bytes_downloaded || 0,
        speed_bps: 0,
        status: h.success ? "completed" : "failed",
        file_path: h.file_path,
      }));
    } else {
      rows = tasks.filter((t) => {
        if (currentFilter === "active") return t.status === "running" || t.status === "queued";
        if (currentFilter === "paused") return t.status === "paused";
        if (currentFilter === "completed") return t.status === "completed";
        if (currentFilter === "failed") return t.status === "failed";
        if (currentFilter.startsWith("cat:")) return inferCategory(t) === currentFilter;
        return true;
      });
    }

    if (q) {
      rows = rows.filter((r) =>
        `${displayName(r)} ${r.target} ${r.target_type}`.toLowerCase().includes(q)
      );
    }

    tbody.innerHTML = "";
    emptyState.style.display = rows.length ? "none" : "block";

    rows.forEach((item) => {
      const tr = document.createElement("tr");
      if (item.id === selectedId) tr.className = "selected";
      const tel = telemetry[item.id] || {};
      const pct = item.status === "completed"
        ? 100
        : item.total_bytes
        ? Math.min(100, Math.round((item.bytes_downloaded / item.total_bytes) * 100))
        : Math.round(tel.pct || 0);

      const fillClass = item.status === "completed" ? "progress-fill done" : item.status === "failed" ? "progress-fill failed" : "progress-fill";

      tr.innerHTML = `
        <td>
          <span class="file-name">${escapeHtml(displayName(item))}</span>
          <span class="file-url">${escapeHtml(item.target)}</span>
        </td>
        <td><span class="route-badge">${escapeHtml(item.target_type)}</span></td>
        <td class="num">${item.total_bytes ? fmtBytes(item.total_bytes) : fmtBytes(item.bytes_downloaded)}</td>
        <td>
          <div class="progress-wrap">
            <div class="progress-bar"><div class="${fillClass}" style="width:${pct}%"></div></div>
            <span class="num">${pct}%</span>
          </div>
        </td>
        <td class="num">${fmtSpeed(item.speed_bps)}</td>
        <td class="num">${escapeHtml(tel.eta || "—")}</td>
        <td><span class="status-pill status-${escapeHtml(item.status)}">${escapeHtml(item.status)}</span></td>
      `;

      tr.addEventListener("click", () => {
        selectedId = item.id;
        renderTable();
        updateButtons();
        updateInspector();
      });
      tbody.appendChild(tr);
    });

    updateCounts();
    updateButtons();
    updateInspector();
  }

  function escapeHtml(str) {
    return String(str ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  // Add task form
  document.getElementById("add-form").addEventListener("submit", async (e) => {
    e.preventDefault();
    const input = document.getElementById("target-input");
    const target = input.value.trim();
    const connections = Number(document.getElementById("conn-select").value) || 16;
    if (!target) return;

    const res = await fetch("/tasks", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ target, connections }),
    });
    if (res.ok) {
      const data = await res.json();
      selectedId = data.id;
      input.value = "";
      if (currentFilter === "history") {
        currentFilter = "all";
      }
    }
  });

  // Toolbar actions
  btnResume.addEventListener("click", () => selectedId && fetch(`/tasks/${selectedId}/resume`, { method: "POST" }));
  btnPause.addEventListener("click", () => selectedId && fetch(`/tasks/${selectedId}/pause`, { method: "POST" }));
  btnOpen.addEventListener("click", () => selectedId && fetch(`/api/tasks/${selectedId}/open`, { method: "POST" }));
  btnDelete.addEventListener("click", async () => {
    if (!selectedId) return;
    await fetch(`/tasks/${selectedId}`, { method: "DELETE" });
    selectedId = null;
  });
  btnClear.addEventListener("click", async () => {
    const done = tasks.filter((t) => t.status === "completed");
    await Promise.all(done.map((t) => fetch(`/tasks/${t.id}`, { method: "DELETE" })));
  });

  // Sidebar navigation
  document.querySelectorAll(".nav-item").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".nav-item").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      currentFilter = btn.dataset.filter;
      if (currentFilter === "history") {
        loadHistory();
      }
      renderTable();
    });
  });

  searchInput.addEventListener("input", renderTable);

  async function loadHistory() {
    try {
      const res = await fetch("/api/history");
      if (res.ok) {
        const data = await res.json();
        historyEntries = data.entries || [];
        renderTable();
      }
    } catch {}
  }

  // SSE live updates
  const es = new EventSource("/api/events");
  es.onmessage = (ev) => {
    sseStatus.textContent = "Connected";
    sseStatus.classList.remove("offline");
    try {
      const payload = JSON.parse(ev.data);
      tasks = payload.tasks || [];
      telemetry = payload.telemetry || {};
      if (currentFilter !== "history") renderTable();
    } catch {}
  };
  es.onerror = () => {
    sseStatus.textContent = "Reconnecting…";
    sseStatus.classList.add("offline");
  };

  loadHistory();
})();
