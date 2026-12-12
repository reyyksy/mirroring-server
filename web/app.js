(() => {
  const state = {
    token: localStorage.getItem('mirroring_token') || '',
    theme: localStorage.getItem('mirroring_theme') === 'light' ? 'light' : 'dark',
    user: null,
    polling: true,
    pollTimer: null,
    history: [],
    maxSamples: 60,
    lastSnapshot: null,
    term: null,
    fitAddon: null,
    termWs: null,
    ctrlActive: false,
    altActive: false,
    shiftActive: false,
    termFullscreen: false,
    kbdVisible: true,
  };

  const $ = (id) => document.getElementById(id);

  function isMobileViewport() {
    return window.innerWidth <= 768;
  }

  // Theme Management (Anthropic / Claude Dark & Light)
  function getTerminalTheme(theme) {
    if (theme === 'light') {
      return {
        background: '#1c1b19',
        foreground: '#f4f3ee',
        cursor: '#d97757',
        cursorAccent: '#1c1b19',
        selectionBackground: 'rgba(217, 119, 87, 0.34)',
      };
    }
    return {
      background: '#141413',
      foreground: '#f4f3ee',
      cursor: '#d97757',
      cursorAccent: '#141413',
      selectionBackground: 'rgba(217, 119, 87, 0.32)',
    };
  }

  function applyTheme(theme) {
    state.theme = theme === 'light' ? 'light' : 'dark';
    document.documentElement.classList.remove('dark', 'light');
    document.documentElement.classList.add(state.theme);
    try {
      localStorage.setItem('mirroring_theme', state.theme);
    } catch (_) {}

    const nextLabel = state.theme === 'dark' ? 'Light' : 'Dark';
    document.querySelectorAll('.theme-label').forEach((el) => {
      el.textContent = nextLabel;
    });

    if (state.term) {
      state.term.options.theme = getTerminalTheme(state.theme);
    }
    drawTelemetryChart();
  }

  function toggleTheme() {
    applyTheme(state.theme === 'dark' ? 'light' : 'dark');
  }

  applyTheme(state.theme);

  document.querySelectorAll('.theme-toggle-btn').forEach((btn) => {
    btn.addEventListener('click', toggleTheme);
  });

  function formatBytes(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
    const units = ['B', 'KB', 'MB', 'GB', 'TB', 'PB'];
    const i = Math.min(Math.floor(Math.log(bytes) / Math.log(1024)), units.length - 1);
    const val = bytes / Math.pow(1024, i);
    return `${val >= 100 ? val.toFixed(0) : val.toFixed(1)} ${units[i]}`;
  }

  function formatUptime(sec) {
    const d = Math.floor(sec / 86400);
    const h = Math.floor((sec % 86400) / 3600);
    const m = Math.floor((sec % 3600) / 60);
    return `${d}d ${h}h ${m}m`;
  }

  function severityClass(pct) {
    if (pct >= 85) return 'crit';
    if (pct >= 65) return 'warn';
    return 'ok';
  }

  function severityLabel(pct, okWord = 'NORMAL') {
    if (pct >= 85) return 'CRITICAL';
    if (pct >= 65) return 'ELEVATED';
    return okWord;
  }

  function escapeHtml(str) {
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  async function apiFetch(url, options = {}) {
    const headers = Object.assign({ 'Content-Type': 'application/json' }, options.headers || {});
    if (state.token) {
      headers['Authorization'] = `Bearer ${state.token}`;
    }
    const resp = await fetch(url, { ...options, headers, credentials: 'same-origin' });
    if (resp.status === 401 && url !== '/api/auth/login') {
      handleUnauthorized();
      throw new Error('Session expired');
    }
    const data = await resp.json().catch(() => ({}));
    if (!resp.ok) {
      throw new Error(data.error || `HTTP ${resp.status}`);
    }
    return data;
  }

  function handleUnauthorized() {
    state.token = '';
    state.user = null;
    localStorage.removeItem('mirroring_token');
    stopPolling();
    setTerminalFullscreen(false);
    disconnectTerminal();
    closeMobileSidebar();
    $('app-shell').classList.add('hidden');
    $('login-screen').classList.remove('hidden');
  }

  function applySessionUser(user) {
    state.user = user;
    $('current-username').textContent = user.username;
    $('user-avatar').textContent = user.username.charAt(0).toUpperCase();

    const badge = $('current-role-badge');
    badge.className = 'role-badge';
    if (user.is_primary) {
      badge.classList.add('primary');
      badge.textContent = 'ROOT ADMIN';
    } else if (user.role === 'admin') {
      badge.classList.add('admin');
      badge.textContent = 'ADMIN';
    } else {
      badge.classList.add('viewer');
      badge.textContent = 'VIEWER';
    }

    $('nav-terminal').classList.toggle('hidden', !user.can_use_terminal);
    $('nav-accounts').classList.toggle('hidden', !user.can_manage_users);
    if ($('mobile-nav-terminal')) {
      $('mobile-nav-terminal').classList.toggle('hidden', !user.can_use_terminal);
    }
    if ($('mobile-nav-accounts')) {
      $('mobile-nav-accounts').classList.toggle('hidden', !user.can_manage_users);
    }

    $('login-screen').classList.add('hidden');
    $('app-shell').classList.remove('hidden');
  }

  // Login Handler
  $('login-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    const errBox = $('login-error');
    const submitBtn = $('login-submit');
    errBox.classList.add('hidden');

    const username = $('login-username').value.trim();
    const password = $('login-password').value;
    if (!username || !password) {
      errBox.textContent = 'Please enter both username and password.';
      errBox.classList.remove('hidden');
      return;
    }

    submitBtn.disabled = true;
    submitBtn.querySelector('span').textContent = 'Authenticating...';

    try {
      const res = await apiFetch('/api/auth/login', {
        method: 'POST',
        body: JSON.stringify({ username, password }),
      });
      state.token = res.token;
      localStorage.setItem('mirroring_token', res.token);
      $('login-password').value = '';
      applySessionUser(res);
      startPolling();
    } catch (err) {
      errBox.textContent = err.message;
      errBox.classList.remove('hidden');
    } finally {
      submitBtn.disabled = false;
      submitBtn.querySelector('span').textContent = 'Sign In to Console';
    }
  });

  $('logout-btn').addEventListener('click', async () => {
    try {
      await apiFetch('/api/auth/logout', { method: 'POST' });
    } catch (_) {}
    handleUnauthorized();
  });

  // Mobile Sidebar Drawer Controls
  function openMobileSidebar() {
    $('sidebar').classList.add('open');
    if ($('sidebar-backdrop')) {
      $('sidebar-backdrop').classList.remove('hidden');
    }
  }

  function closeMobileSidebar() {
    $('sidebar').classList.remove('open');
    if ($('sidebar-backdrop')) {
      $('sidebar-backdrop').classList.add('hidden');
    }
  }

  $('mobile-menu-btn').addEventListener('click', () => {
    if ($('sidebar').classList.contains('open')) {
      closeMobileSidebar();
    } else {
      openMobileSidebar();
    }
  });

  if ($('sidebar-close-btn')) {
    $('sidebar-close-btn').addEventListener('click', closeMobileSidebar);
  }

  if ($('sidebar-backdrop')) {
    $('sidebar-backdrop').addEventListener('click', closeMobileSidebar);
  }

  // Navigation (Desktop Sidebar + Mobile Bottom Tab Bar)
  const viewTitles = {
    overview: 'Overview & Metrics',
    storage: 'Storage & Network',
    processes: 'Processes & Sensors',
    terminal: 'Remote Terminal',
    accounts: 'Accounts & Access',
  };

  function switchView(view) {
    if (view !== 'terminal' && state.termFullscreen) {
      setTerminalFullscreen(false);
    }

    document.querySelectorAll('.nav-item').forEach((n) => {
      const active = n.dataset.view === view;
      n.classList.toggle('active', active);
      n.setAttribute('aria-selected', active ? 'true' : 'false');
    });

    document.querySelectorAll('.mobile-nav-item').forEach((m) => {
      m.classList.toggle('active', m.dataset.view === view);
    });

    document.querySelectorAll('.view-panel').forEach((p) => {
      p.classList.toggle('hidden', p.id !== `view-${view}`);
    });

    $('view-title').textContent = viewTitles[view] || 'Console';
    closeMobileSidebar();

    if (view === 'overview') {
      requestAnimationFrame(drawTelemetryChart);
    } else if (view === 'terminal') {
      initTerminal();
    } else if (view === 'accounts') {
      loadUsers();
    }
  }

  document.querySelectorAll('.nav-item').forEach((btn) => {
    btn.addEventListener('click', () => switchView(btn.dataset.view));
  });

  document.querySelectorAll('.mobile-nav-item').forEach((btn) => {
    btn.addEventListener('click', () => switchView(btn.dataset.view));
  });

  // Polling Controls
  $('toggle-poll-btn').addEventListener('click', () => {
    state.polling = !state.polling;
    const pill = $('live-status-pill');
    const btn = $('toggle-poll-btn');
    const fullLabel = btn.querySelector('.poll-label-full');
    const shortLabel = btn.querySelector('.poll-label-short');
    if (state.polling) {
      pill.classList.remove('paused');
      $('live-status-text').textContent = 'LIVE · 2s';
      if (fullLabel) fullLabel.textContent = 'Pause Stream';
      if (shortLabel) shortLabel.textContent = 'Pause';
      btn.setAttribute('aria-pressed', 'false');
      fetchMetrics();
    } else {
      pill.classList.add('paused');
      $('live-status-text').textContent = 'PAUSED';
      if (fullLabel) fullLabel.textContent = 'Resume Stream';
      if (shortLabel) shortLabel.textContent = 'Resume';
      btn.setAttribute('aria-pressed', 'true');
    }
  });

  $('manual-refresh-btn').addEventListener('click', () => fetchMetrics());

  function startPolling() {
    stopPolling();
    fetchMetrics();
    state.pollTimer = setInterval(() => {
      if (state.polling) fetchMetrics();
    }, 2000);
  }

  function stopPolling() {
    if (state.pollTimer) {
      clearInterval(state.pollTimer);
      state.pollTimer = null;
    }
  }

  async function fetchMetrics() {
    try {
      const snap = await apiFetch('/api/metrics');
      state.lastSnapshot = snap;
      state.history.push({
        ts: snap.timestamp_unix,
        cpu: snap.cpu_global_usage,
        ram: snap.memory_usage_percent,
      });
      if (state.history.length > state.maxSamples) {
        state.history.shift();
      }
      renderMetrics(snap);
    } catch (err) {
      console.error('Telemetry error:', err);
    }
  }

  function renderMetrics(s) {
    $('sidebar-host').textContent = s.hostname;
    $('sys-meta-line').textContent = `${s.hostname} · ${s.os_name} ${s.os_version} · Kernel ${s.kernel_version}`;

    // CPU KPI
    const cpuPct = s.cpu_global_usage || 0;
    const cpuCls = severityClass(cpuPct);
    $('kpi-cpu-cores').textContent = `${s.physical_cores}P / ${s.logical_cores}T`;
    $('kpi-cpu-val').textContent = `${cpuPct.toFixed(1)}%`;
    $('kpi-cpu-status').className = `status-badge ${cpuCls}`;
    $('kpi-cpu-status').textContent = severityLabel(cpuPct);
    $('kpi-cpu-bar').className = `progress-fill ${cpuCls}`;
    $('kpi-cpu-bar').style.width = `${Math.min(100, cpuPct)}%`;
    $('kpi-cpu-sub').textContent = `Load: ${s.load_avg.map((v) => v.toFixed(2)).join(', ')}`;

    // RAM KPI
    const ramPct = s.memory_usage_percent || 0;
    const ramCls = severityClass(ramPct);
    $('kpi-ram-cap').textContent = `${formatBytes(s.memory_used_bytes)} / ${formatBytes(s.memory_total_bytes)}`;
    $('kpi-ram-val').textContent = `${ramPct.toFixed(1)}%`;
    $('kpi-ram-status').className = `status-badge ${ramCls}`;
    $('kpi-ram-status').textContent = severityLabel(ramPct, 'OPTIMAL');
    $('kpi-ram-bar').className = `progress-fill ${ramCls}`;
    $('kpi-ram-bar').style.width = `${Math.min(100, ramPct)}%`;
    $('kpi-ram-sub').textContent = `Swap: ${s.swap_usage_percent.toFixed(1)}% (${formatBytes(s.swap_used_bytes)} / ${formatBytes(s.swap_total_bytes)})`;

    // Root Storage KPI
    const rootDisk = s.disks.find((d) => d.mount_point === '/') || s.disks[0];
    if (rootDisk) {
      const dCls = severityClass(rootDisk.usage_percent);
      $('kpi-disk-cap').textContent = `${formatBytes(rootDisk.used_bytes)} / ${formatBytes(rootDisk.total_bytes)}`;
      $('kpi-disk-val').textContent = `${rootDisk.usage_percent.toFixed(1)}%`;
      $('kpi-disk-status').className = `status-badge ${dCls}`;
      $('kpi-disk-status').textContent = severityLabel(rootDisk.usage_percent, 'HEALTHY');
      $('kpi-disk-bar').className = `progress-fill ${dCls}`;
      $('kpi-disk-bar').style.width = `${Math.min(100, rootDisk.usage_percent)}%`;
      $('kpi-disk-sub').textContent = `Available: ${formatBytes(rootDisk.available_bytes)} (${rootDisk.mount_point})`;
    }

    // Uptime & Net KPI
    const totalRx = s.networks.reduce((acc, n) => acc + n.rx_bytes_per_sec, 0);
    const totalTx = s.networks.reduce((acc, n) => acc + n.tx_bytes_per_sec, 0);
    $('kpi-arch').textContent = s.architecture;
    $('kpi-uptime-val').textContent = formatUptime(s.uptime_seconds);
    $('kpi-cpu-model').textContent = s.cpu_brand;
    $('kpi-cpu-model').title = s.cpu_brand;
    $('kpi-net-rate').textContent = `RX ${formatBytes(totalRx)}/s · TX ${formatBytes(totalTx)}/s`;

    // Cores Grid
    $('core-count-badge').textContent = `${s.cpu_cores.length} THREADS`;
    $('cpu-cores-grid').innerHTML = s.cpu_cores
      .map((c) => {
        const cls = severityClass(c.usage);
        return `
          <div class="core-tile">
            <div class="core-top">
              <span>${escapeHtml(c.name)}</span>
              <strong>${c.usage.toFixed(0)}%</strong>
            </div>
            <div class="progress-track">
              <div class="progress-fill ${cls}" style="width:${Math.min(100, c.usage)}%"></div>
            </div>
            <div class="core-freq">${c.frequency_mhz} MHz</div>
          </div>
        `;
      })
      .join('');

    // Storage Table
    $('disks-tbody').innerHTML = s.disks
      .map((d) => {
        const cls = severityClass(d.usage_percent);
        return `
          <tr>
            <td class="mono"><strong>${escapeHtml(d.mount_point)}</strong></td>
            <td class="mono">${escapeHtml(d.name)}</td>
            <td class="mono">${escapeHtml(d.file_system)} · ${escapeHtml(d.kind)}</td>
            <td class="mono">${formatBytes(d.used_bytes)} / ${formatBytes(d.total_bytes)}</td>
            <td class="mono">${formatBytes(d.available_bytes)}</td>
            <td>
              <div style="display:flex;align-items:center;gap:8px;">
                <div class="progress-track" style="flex:1;min-width:60px;">
                  <div class="progress-fill ${cls}" style="width:${Math.min(100, d.usage_percent)}%"></div>
                </div>
                <span class="mono" style="font-size:11px;width:42px;text-align:right;">${d.usage_percent.toFixed(1)}%</span>
              </div>
            </td>
          </tr>
        `;
      })
      .join('');

    // Network Table
    $('networks-tbody').innerHTML = s.networks
      .map(
        (n) => `
          <tr>
            <td class="mono"><strong>${escapeHtml(n.interface)}</strong></td>
            <td class="mono">${formatBytes(n.rx_bytes_per_sec)}/s</td>
            <td class="mono">${formatBytes(n.tx_bytes_per_sec)}/s</td>
            <td class="mono">${formatBytes(n.rx_bytes_total)}</td>
            <td class="mono">${formatBytes(n.tx_bytes_total)}</td>
          </tr>
        `
      )
      .join('');

    renderProcesses(s.top_processes);

    // Sensors
    if (!s.temperatures || s.temperatures.length === 0) {
      $('sensors-grid').innerHTML = `<p class="panel-sub">No thermal sensors exposed by kernel in this environment.</p>`;
    } else {
      $('sensors-grid').innerHTML = s.temperatures
        .map((t) => {
          const val = t.temperature_c != null ? `${t.temperature_c.toFixed(1)} °C` : 'N/A';
          return `
            <div class="sensor-tile">
              <div class="kpi-label">${escapeHtml(t.label)}</div>
              <div class="kpi-value mono" style="font-size:16px;margin-top:3px;">${val}</div>
            </div>
          `;
        })
        .join('');
    }

    drawTelemetryChart();
  }

  function renderProcesses(list) {
    const query = ($('process-filter').value || '').trim().toLowerCase();
    const filtered = query
      ? list.filter((p) => p.name.toLowerCase().includes(query) || String(p.pid).includes(query))
      : list;

    $('processes-tbody').innerHTML = filtered
      .map(
        (p) => `
          <tr>
            <td class="mono">${p.pid}</td>
            <td class="mono"><strong>${escapeHtml(p.name)}</strong></td>
            <td class="mono">${p.cpu_usage.toFixed(1)}%</td>
            <td class="mono">${formatBytes(p.memory_bytes)}</td>
            <td class="mono">${escapeHtml(p.status)}</td>
          </tr>
        `
      )
      .join('');
  }

  $('process-filter').addEventListener('input', () => {
    if (state.lastSnapshot) renderProcesses(state.lastSnapshot.top_processes);
  });

  // Streaming Canvas Chart (Theme-Aware Anthropic Terracotta & Warm Amber)
  function drawTelemetryChart() {
    const canvas = $('telemetry-chart');
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const rect = canvas.getBoundingClientRect();
    if (rect.width === 0 || rect.height === 0) return;

    canvas.width = rect.width * dpr;
    canvas.height = rect.height * dpr;
    const ctx = canvas.getContext('2d');
    ctx.scale(dpr, dpr);

    const isLight = state.theme === 'light';
    const gridColor = isLight ? 'rgba(25, 25, 24, 0.08)' : 'rgba(235, 230, 220, 0.10)';
    const labelColor = isLight ? '#66635b' : '#a8a49b';
    const cpuStroke = isLight ? '#c96442' : '#d97757';
    const cpuFill = isLight ? 'rgba(201, 100, 66, 0.14)' : 'rgba(217, 119, 87, 0.16)';
    const ramStroke = isLight ? '#7a6855' : '#e2b170';

    const w = rect.width;
    const h = rect.height;
    const padL = 34;
    const padR = 10;
    const padT = 10;
    const padB = 20;
    const plotW = w - padL - padR;
    const plotH = h - padT - padB;

    ctx.clearRect(0, 0, w, h);

    ctx.font = '10.5px "JetBrains Mono", monospace';
    ctx.textAlign = 'right';
    ctx.textBaseline = 'middle';
    [0, 25, 50, 75, 100].forEach((pct) => {
      const y = padT + plotH - (pct / 100) * plotH;
      ctx.strokeStyle = gridColor;
      ctx.lineWidth = 1;
      ctx.beginPath();
      ctx.moveTo(padL, y);
      ctx.lineTo(w - padR, y);
      ctx.stroke();

      ctx.fillStyle = labelColor;
      ctx.fillText(`${pct}%`, padL - 5, y);
    });

    const samples = state.history;
    if (samples.length < 2) return;

    const stepX = plotW / (state.maxSamples - 1);
    const startOffset = state.maxSamples - samples.length;

    ctx.beginPath();
    samples.forEach((pt, idx) => {
      const x = padL + (startOffset + idx) * stepX;
      const y = padT + plotH - (Math.min(100, pt.cpu) / 100) * plotH;
      if (idx === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.strokeStyle = cpuStroke;
    ctx.lineWidth = 2;
    ctx.stroke();

    const lastX = padL + (startOffset + samples.length - 1) * stepX;
    const firstX = padL + startOffset * stepX;
    ctx.lineTo(lastX, padT + plotH);
    ctx.lineTo(firstX, padT + plotH);
    ctx.closePath();
    ctx.fillStyle = cpuFill;
    ctx.fill();

    ctx.save();
    ctx.setLineDash([5, 4]);
    ctx.beginPath();
    samples.forEach((pt, idx) => {
      const x = padL + (startOffset + idx) * stepX;
      const y = padT + plotH - (Math.min(100, pt.ram) / 100) * plotH;
      if (idx === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    });
    ctx.strokeStyle = ramStroke;
    ctx.lineWidth = 2;
    ctx.stroke();
    ctx.restore();
  }

  function refitTerminal() {
    if (state.fitAddon && state.term) {
      state.fitAddon.fit();
      sendTerminalResize();
    }
  }

  window.addEventListener('resize', () => {
    drawTelemetryChart();
    syncMobileNativeKeyboardPolicy();
    refitTerminal();
  });

  if (window.visualViewport) {
    window.visualViewport.addEventListener('resize', () => {
      refitTerminal();
    });
  }

  // Terminal Fullscreen Mode
  function setTerminalFullscreen(enabled) {
    state.termFullscreen = Boolean(enabled);
    const card = $('terminal-card');
    const btn = $('term-fullscreen-btn');
    const lbl = $('term-fullscreen-label');
    if (card) {
      card.classList.toggle('is-fullscreen', state.termFullscreen);
    }
    if (btn) {
      btn.setAttribute('aria-pressed', state.termFullscreen ? 'true' : 'false');
      btn.classList.toggle('is-active', state.termFullscreen);
    }
    if (lbl) {
      lbl.textContent = state.termFullscreen ? 'Exit' : 'Full';
    }
    document.body.style.overflow = state.termFullscreen ? 'hidden' : '';
    setTimeout(refitTerminal, 40);
  }

  if ($('term-fullscreen-btn')) {
    $('term-fullscreen-btn').addEventListener('click', () => {
      setTerminalFullscreen(!state.termFullscreen);
    });
  }

  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && state.termFullscreen && !isMobileViewport()) {
      setTerminalFullscreen(false);
    }
  });

  // Show / Hide Built-in Virtual Keyboard on Mobile
  function setVirtualKeyboardVisible(visible) {
    state.kbdVisible = Boolean(visible);
    const card = $('terminal-card');
    const btn = $('term-kbd-toggle-btn');
    if (card) {
      card.classList.toggle('kbd-collapsed', !state.kbdVisible);
    }
    if (btn) {
      btn.setAttribute('aria-pressed', state.kbdVisible ? 'true' : 'false');
      btn.classList.toggle('is-active', state.kbdVisible);
    }
    setTimeout(refitTerminal, 40);
  }

  if ($('term-kbd-toggle-btn')) {
    $('term-kbd-toggle-btn').classList.add('is-active');
    $('term-kbd-toggle-btn').addEventListener('click', () => {
      setVirtualKeyboardVisible(!state.kbdVisible);
    });
  }

  // Suppress OS Mobile Keyboard when Built-in Virtual Keyboard is active
  function syncMobileNativeKeyboardPolicy() {
    const container = $('terminal-container');
    if (!container) return;
    const helperTextarea = container.querySelector('.xterm-helper-textarea');
    if (!helperTextarea) return;

    if (isMobileViewport()) {
      helperTextarea.setAttribute('inputmode', 'none');
      helperTextarea.setAttribute('readonly', 'readonly');
    } else {
      helperTextarea.removeAttribute('inputmode');
      helperTextarea.removeAttribute('readonly');
    }
  }

  // Built-in Claude Virtual Keyboard State & Key Encoding
  function updateKeyboardKeyStates() {
    const ctrlBtn = $('ckey-ctrl');
    const altBtn = $('ckey-alt');
    const shiftBtn = $('ckey-shift');

    if (ctrlBtn) {
      ctrlBtn.classList.toggle('active', state.ctrlActive);
      ctrlBtn.setAttribute('aria-pressed', state.ctrlActive ? 'true' : 'false');
    }
    if (altBtn) {
      altBtn.classList.toggle('active', state.altActive);
      altBtn.setAttribute('aria-pressed', state.altActive ? 'true' : 'false');
    }
    if (shiftBtn) {
      shiftBtn.classList.toggle('active', state.shiftActive);
      shiftBtn.setAttribute('aria-pressed', state.shiftActive ? 'true' : 'false');
    }

    document.querySelectorAll('#kbd-layer-alpha .ckey-char').forEach((btn) => {
      const base = btn.dataset.ch || '';
      btn.textContent = state.shiftActive ? base.toUpperCase() : base.toLowerCase();
    });
  }

  function clearVirtualModifiers() {
    state.ctrlActive = false;
    state.altActive = false;
    state.shiftActive = false;
    updateKeyboardKeyStates();
  }

  function encodeVirtualInput(raw) {
    if (!raw) return raw;
    let out = raw;

    if (state.ctrlActive) {
      if (out.length === 1) {
        const upper = out.toUpperCase();
        const code = upper.charCodeAt(0);
        if (code >= 64 && code <= 95) {
          out = String.fromCharCode(code - 64);
        } else if (out === ' ') {
          out = '\x00';
        } else if (out === '-' || out === '/') {
          out = '\x1f';
        } else if (out === '?') {
          out = '\x7f';
        }
      }
      state.ctrlActive = false;
    }

    if (state.altActive) {
      out = '\x1b' + out;
      state.altActive = false;
    }

    updateKeyboardKeyStates();
    return out;
  }

  function sendRawTerminalBytes(rawData) {
    if (state.termWs && state.termWs.readyState === WebSocket.OPEN) {
      state.termWs.send(JSON.stringify({ type: 'input', data: rawData }));
    }
  }

  const claudeKbd = $('claude-virtual-kbd');
  if (claudeKbd) {
    claudeKbd.addEventListener('pointerdown', (e) => {
      const btn = e.target.closest('.ckey');
      if (!btn) return;
      e.preventDefault();

      const mod = btn.dataset.mod;
      if (mod === 'ctrl') {
        state.ctrlActive = !state.ctrlActive;
        updateKeyboardKeyStates();
        return;
      }
      if (mod === 'alt') {
        state.altActive = !state.altActive;
        updateKeyboardKeyStates();
        return;
      }

      const action = btn.dataset.action;
      if (action === 'shift') {
        state.shiftActive = !state.shiftActive;
        updateKeyboardKeyStates();
        return;
      }
      if (action === 'layer-sym') {
        $('kbd-layer-alpha').classList.add('hidden');
        $('kbd-layer-sym').classList.remove('hidden');
        return;
      }
      if (action === 'layer-abc') {
        $('kbd-layer-sym').classList.add('hidden');
        $('kbd-layer-alpha').classList.remove('hidden');
        return;
      }

      const ch = btn.dataset.ch;
      if (ch) {
        const charToSend = state.shiftActive ? ch.toUpperCase() : ch.toLowerCase();
        if (state.shiftActive) {
          state.shiftActive = false;
        }
        const finalSeq = encodeVirtualInput(charToSend);
        sendRawTerminalBytes(finalSeq);
        return;
      }

      const seq = btn.dataset.seq;
      if (seq) {
        const finalSeq = (state.ctrlActive || state.altActive)
          ? encodeVirtualInput(seq)
          : seq;
        sendRawTerminalBytes(finalSeq);
      }
    });
  }

  // Web Terminal (xterm.js + WebSocket PTY)
  function initTerminal() {
    if (!state.term && window.Terminal) {
      const mobile = isMobileViewport();
      state.term = new window.Terminal({
        cursorBlink: true,
        fontFamily: '"JetBrains Mono", monospace',
        fontSize: mobile ? 11.5 : 13,
        theme: getTerminalTheme(state.theme),
      });
      if (window.FitAddon) {
        state.fitAddon = new window.FitAddon.FitAddon();
        state.term.loadAddon(state.fitAddon);
      }
      state.term.open($('terminal-container'));
      syncMobileNativeKeyboardPolicy();

      state.term.onData((data) => {
        const finalData = (state.ctrlActive || state.altActive)
          ? encodeVirtualInput(data)
          : data;
        sendRawTerminalBytes(finalData);
      });
    }

    syncMobileNativeKeyboardPolicy();

    if (state.fitAddon) {
      setTimeout(() => {
        state.fitAddon.fit();
        sendTerminalResize();
      }, 60);
    }

    if (!state.termWs || state.termWs.readyState !== WebSocket.OPEN) {
      connectTerminal();
    }
  }

  function sendTerminalResize() {
    if (state.term && state.termWs && state.termWs.readyState === WebSocket.OPEN) {
      state.termWs.send(
        JSON.stringify({
          type: 'resize',
          cols: state.term.cols,
          rows: state.term.rows,
        })
      );
    }
  }

  function connectTerminal() {
    disconnectTerminal();
    clearVirtualModifiers();
    const badge = $('term-conn-badge');
    badge.className = 'status-badge warn';
    badge.textContent = 'CONNECTING';

    const proto = window.location.protocol === 'https:' ? 'wss:' : 'ws:';
    const wsUrl = `${proto}//${window.location.host}/ws/terminal?token=${encodeURIComponent(state.token)}`;
    const ws = new WebSocket(wsUrl);
    ws.binaryType = 'arraybuffer';
    state.termWs = ws;

    ws.onopen = () => {
      badge.className = 'status-badge ok';
      badge.textContent = 'CONNECTED';
      if (state.fitAddon) state.fitAddon.fit();
      sendTerminalResize();
      if (state.term && !isMobileViewport()) {
        state.term.focus();
      }
    };

    ws.onmessage = (ev) => {
      if (!state.term) return;
      if (ev.data instanceof ArrayBuffer) {
        state.term.write(new Uint8Array(ev.data));
      } else if (typeof ev.data === 'string') {
        try {
          const parsed = JSON.parse(ev.data);
          if (parsed.type === 'pong') return;
        } catch (_) {}
        state.term.write(ev.data);
      }
    };

    ws.onclose = () => {
      badge.className = 'status-badge crit';
      badge.textContent = 'DISCONNECTED';
    };

    ws.onerror = () => {
      badge.className = 'status-badge crit';
      badge.textContent = 'ERROR';
    };
  }

  function disconnectTerminal() {
    if (state.termWs) {
      try {
        state.termWs.close();
      } catch (_) {}
      state.termWs = null;
    }
  }

  $('term-reconnect-btn').addEventListener('click', () => connectTerminal());
  $('term-clear-btn').addEventListener('click', () => {
    if (state.term) state.term.clear();
  });

  // Accounts Management
  function showAccountAlert(msg, isError = false) {
    const el = $('accounts-alert');
    el.textContent = msg;
    el.className = `alert ${isError ? 'alert-danger' : 'alert-success'}`;
    el.classList.remove('hidden');
  }

  async function loadUsers() {
    try {
      const res = await apiFetch('/api/users');
      const users = res.users || [];
      $('users-tbody').innerHTML = users
        .map((u) => {
          const roleTag = u.is_primary
            ? '<span class="role-badge primary">ROOT ADMIN</span>'
            : u.role === 'admin'
            ? '<span class="role-badge admin">ADMIN</span>'
            : '<span class="role-badge viewer">VIEWER</span>';

          const scope = u.is_primary
            ? 'Full Control · CLI-Locked Credentials'
            : u.role === 'admin'
            ? 'Metrics + Terminal + Secondary Users'
            : 'Read-Only Telemetry';

          const updated = new Date(u.updated_at).toLocaleDateString();

          const actions = u.is_primary
            ? `<span class="meta-line mono">Managed via CLI</span>`
            : `<div class="btn-group">
                 <button class="btn btn-secondary btn-sm" data-edit-id="${escapeHtml(u.id)}" data-edit-name="${escapeHtml(u.username)}" data-edit-role="${escapeHtml(u.role)}">Edit</button>
                 <button class="btn btn-danger btn-sm" data-del-id="${escapeHtml(u.id)}" data-del-name="${escapeHtml(u.username)}">Delete</button>
               </div>`;

          return `
            <tr>
              <td class="mono"><strong>${escapeHtml(u.username)}</strong></td>
              <td>${roleTag}</td>
              <td>${scope}</td>
              <td class="mono">${updated}</td>
              <td>${actions}</td>
            </tr>
          `;
        })
        .join('');

      document.querySelectorAll('[data-edit-id]').forEach((btn) => {
        btn.addEventListener('click', () => {
          $('edit-user-id').value = btn.dataset.editId;
          $('user-form-username').value = btn.dataset.editName;
          $('user-form-role').value = btn.dataset.editRole;
          $('user-form-password').value = '';
          $('user-form-password-label').textContent = 'New Password (leave blank to keep)';
          $('user-form-title').textContent = `Edit Account: ${btn.dataset.editName}`;
          $('user-form-submit').textContent = 'Save Changes';
          $('user-form-cancel').classList.remove('hidden');
        });
      });

      document.querySelectorAll('[data-del-id]').forEach((btn) => {
        btn.addEventListener('click', async () => {
          const targetName = btn.dataset.delName;
          if (!confirm(`Delete secondary account "${targetName}"?`)) return;
          try {
            await apiFetch(`/api/users/${encodeURIComponent(btn.dataset.delId)}`, {
              method: 'DELETE',
            });
            showAccountAlert(`Account '${targetName}' deleted.`);
            loadUsers();
          } catch (err) {
            showAccountAlert(err.message, true);
          }
        });
      });
    } catch (err) {
      showAccountAlert(err.message, true);
    }
  }

  function resetUserForm() {
    $('edit-user-id').value = '';
    $('user-form-username').value = '';
    $('user-form-password').value = '';
    $('user-form-role').value = 'admin';
    $('user-form-password-label').textContent = 'Password';
    $('user-form-title').textContent = 'Create Secondary Account';
    $('user-form-submit').textContent = 'Create Account';
    $('user-form-cancel').classList.add('hidden');
  }

  $('user-form-cancel').addEventListener('click', resetUserForm);

  $('user-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    const editId = $('edit-user-id').value;
    const username = $('user-form-username').value.trim();
    const password = $('user-form-password').value;
    const role = $('user-form-role').value;

    try {
      if (editId) {
        const payload = { username, role };
        if (password) payload.password = password;
        await apiFetch(`/api/users/${encodeURIComponent(editId)}`, {
          method: 'PUT',
          body: JSON.stringify(payload),
        });
        showAccountAlert(`Updated account '${username}'.`);
      } else {
        if (!password || password.length < 4) {
          showAccountAlert('Password must be at least 4 characters.', true);
          return;
        }
        await apiFetch('/api/users', {
          method: 'POST',
          body: JSON.stringify({ username, password, role }),
        });
        showAccountAlert(`Created secondary account '${username}'.`);
      }
      resetUserForm();
      loadUsers();
    } catch (err) {
      showAccountAlert(err.message, true);
    }
  });

  // Bootstrap Session Check
  (async function bootstrap() {
    try {
      const me = await apiFetch('/api/auth/me');
      applySessionUser(me);
      startPolling();
    } catch (_) {
      $('login-screen').classList.remove('hidden');
    }
  })();
})();
