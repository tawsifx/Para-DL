(() => {
  const INSTALL_CMDS = {
    brew: "brew tap tawsifx/tap && brew install parallel-dl",
    self: "paradl install tawsifx/Para-DL",
    win: "irm https://paradl.pages.dev/releases/v1.2.0/paradl-v1.2.0-windows-x86_64.exe -OutFile paraDL-Setup.exe; .\\paraDL-Setup.exe",
    cargo: "cargo build --release --bin paradl --features media"
  };

  const ROUTES = {
    http: {
      crate: "paradl-engine · paradl-watchdog",
      cmd: 'paradl "https://releases.ubuntu.com/24.04/ubuntu-24.04.1-desktop-amd64.iso" -c 16 -o ./downloads',
      desc: "Splits range-capable HTTP(S) transfers into up to 16 concurrent streams, monitors throughput against a rolling p90 baseline, and recycles stalled sockets in-process without restarting the transfer."
    },
    pip: {
      crate: "paradl-package · paradl-net",
      cmd: "paradl pip install requests fastapi",
      desc: "Resolves root and transitive Python wheels, prefetches them in parallel with 16 channels, verifies SHA-256 digests, and installs offline via uv (or python -m pip)."
    },
    brew: {
      crate: "paradl-package · paradl-net",
      cmd: "paradl brew install wget && paradl brew upgrade",
      desc: "Resolves Homebrew bottles and uninstalled dependencies, prefetches verified archives into Homebrew's cache, and pours non-interactively with live progress bars."
    },
    github: {
      crate: "paradl-net · paradl-postproc",
      cmd: "paradl install BurntSushi/ripgrep",
      desc: "Queries GitHub Releases, scores the best asset for your OS and architecture, verifies SHA-256SUMS, extracts the binary, and installs it."
    },
    hf: {
      crate: "paradl-net · paradl-engine",
      cmd: 'paradl "hf:TheBloke/Llama-2-7B-GGUF" --asset "*Q4_K_M.gguf" -o ./models',
      desc: "Downloads GGUF weights, safetensors, and model shards from Hugging Face with 16-channel acceleration and resume support."
    },
    ipsw: {
      crate: "paradl-net · paradl-postproc",
      cmd: 'paradl "ipsw:iPhone 16 Pro" -o ./downloads',
      desc: "Resolves Apple IPSW firmware builds by device identifier or marketing name and verifies integrity."
    },
    media: {
      crate: "paradl-media · yt-dlp-rs",
      cmd: 'paradl -v -Q 4k --subs "https://youtube.com/watch?v=..." -o ./videos',
      desc: "Routes media URLs and track searches to the pure-Rust yt-dlp-rs worker over the versioned paradl-media/1 protocol—zero Python required."
    },
    diag: {
      crate: "paradl-app · paradl-store",
      cmd: "paradl doctor && paradl netprobe https://example.com/large.bin",
      desc: "Checks toolchain readiness, worker discovery, and probes server Range support across 1, 4, and 16 connections."
    }
  };

  // Install tabs
  const installCmdEl = document.getElementById("install-cmd");
  const copyInstallBtn = document.getElementById("copy-install");
  document.querySelectorAll(".tab-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".tab-btn").forEach((b) => {
        b.classList.remove("active");
        b.setAttribute("aria-selected", "false");
      });
      btn.classList.add("active");
      btn.setAttribute("aria-selected", "true");
      installCmdEl.textContent = INSTALL_CMDS[btn.dataset.install];
    });
  });

  function copyWithFeedback(btn, text) {
    navigator.clipboard.writeText(text).then(() => {
      const span = btn.querySelector("span") || btn;
      const prev = span.textContent;
      span.textContent = "Copied";
      setTimeout(() => { span.textContent = prev; }, 1400);
    });
  }

  copyInstallBtn.addEventListener("click", () => {
    copyWithFeedback(copyInstallBtn, installCmdEl.textContent);
  });

  // Route patchbay tabs
  const routeCrateEl = document.getElementById("route-crate");
  const routeCmdEl = document.getElementById("route-cmd-text");
  const routeDescEl = document.getElementById("route-desc");
  const copyRouteBtn = document.getElementById("copy-route");

  document.querySelectorAll(".route-tab").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".route-tab").forEach((b) => {
        b.classList.remove("active");
        b.setAttribute("aria-selected", "false");
      });
      btn.classList.add("active");
      btn.setAttribute("aria-selected", "true");
      const r = ROUTES[btn.dataset.route];
      routeCrateEl.textContent = r.crate;
      routeCmdEl.textContent = r.cmd;
      routeDescEl.textContent = r.desc;
    });
  });

  copyRouteBtn.addEventListener("click", () => {
    copyWithFeedback(copyRouteBtn, routeCmdEl.textContent);
  });

  // Highlight visitor's OS row and set primary hero download button
  const ua = navigator.userAgent.toLowerCase();
  const heroDl = document.getElementById("hero-primary-dl");
  const heroLabel = document.getElementById("hero-dl-label");
  let detected = null;
  if (ua.includes("win")) {
    detected = "windows-x86_64";
    if (heroDl && heroLabel) {
      heroDl.href = "/releases/v1.2.0/paradl-v1.2.0-windows-x86_64.exe";
      heroLabel.textContent = "Download paraDL v1.2.0 (.exe)";
    }
  } else if (ua.includes("mac")) {
    detected = "macos-arm64";
    if (heroDl && heroLabel) {
      heroDl.href = "/releases/v1.2.0/paradl-v1.2.0-macos-arm64.dmg";
      heroLabel.textContent = "Download paraDL v1.2.0 (.dmg)";
    }
  } else if (ua.includes("linux")) {
    detected = "linux-x86_64";
    if (heroDl && heroLabel) {
      heroDl.href = "/releases/v1.2.0/paradl-v1.2.0-linux-x86_64.deb";
      heroLabel.textContent = "Download paraDL v1.2.0 (.deb)";
    }
  }
  if (detected) {
    const row = document.querySelector(`tr[data-platform="${detected}"]`);
    if (row) row.classList.add("is-detected");
  }

  // 16-Channel Patchbay Meter Bridge
  const bridge = document.getElementById("meter-bridge");
  const led = document.getElementById("rack-led");
  const stateEl = document.getElementById("watchdog-state");
  const speedEl = document.getElementById("tel-speed");
  const cyclesEl = document.getElementById("tel-cycles");
  const throttleBtn = document.getElementById("throttle-btn");

  const fills = [];
  for (let i = 1; i <= 16; i++) {
    const col = document.createElement("div");
    col.className = "meter-col";
    const track = document.createElement("div");
    track.className = "meter-track";
    const fill = document.createElement("div");
    fill.className = "meter-fill";
    fill.style.height = `${76 + Math.round(Math.random() * 18)}%`;
    track.appendChild(fill);
    const lbl = document.createElement("span");
    lbl.className = "meter-label";
    lbl.textContent = String(i).padStart(2, "0");
    col.appendChild(track);
    col.appendChild(lbl);
    bridge.appendChild(col);
    fills.push(fill);
  }

  let simPhase = "locked";
  let cycles = 0;

  setInterval(() => {
    if (simPhase !== "locked") return;
    let sum = 0;
    fills.forEach((f) => {
      const h = 74 + Math.round(Math.random() * 20);
      f.style.height = `${h}%`;
      sum += h;
    });
    speedEl.textContent = `${((sum / 16) * 1.12).toFixed(1)} MB/s`;
  }, 650);

  throttleBtn.addEventListener("click", () => {
    if (simPhase !== "locked") return;
    simPhase = "throttled";
    throttleBtn.disabled = true;
    led.classList.add("throttled");
    stateEl.classList.add("throttled");
    stateEl.textContent = "WATCHDOG: P90 DRIFT";
    speedEl.textContent = "38.4 MB/s";

    const victims = [2, 5, 7, 10, 12, 14];
    victims.forEach((idx) => {
      fills[idx].classList.add("throttled");
      fills[idx].style.height = "14%";
    });

    setTimeout(() => {
      simPhase = "recycling";
      stateEl.textContent = "WATCHDOG: CYCLING SOCKETS";
      cycles += 1;
      cyclesEl.textContent = String(cycles);
      victims.forEach((idx) => {
        fills[idx].classList.remove("throttled");
        fills[idx].classList.add("recycling");
        fills[idx].style.height = "52%";
      });
    }, 900);

    setTimeout(() => {
      simPhase = "locked";
      led.classList.remove("throttled");
      stateEl.classList.remove("throttled");
      stateEl.textContent = "WATCHDOG: LOCKED";
      speedEl.textContent = "96.8 MB/s";
      victims.forEach((idx) => {
        fills[idx].classList.remove("recycling");
        fills[idx].style.height = `${82 + Math.round(Math.random() * 12)}%`;
      });
      throttleBtn.disabled = false;
    }, 1850);
  });
})();
