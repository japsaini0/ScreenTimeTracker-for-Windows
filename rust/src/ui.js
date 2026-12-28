function getLocalDateStr(d = new Date()) {
  const y = d.getFullYear();
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

function shiftDateStr(dateStr, deltaDays) {
  const [y, m, d] = dateStr.split('-').map(Number);
  const dt = new Date(y, m - 1, d + deltaDays);
  return getLocalDateStr(dt);
}

function parseLocalDate(dateStr) {
  const [y, m, d] = dateStr.split('-').map(Number);
  return new Date(y, m - 1, d);
}

function escapeHtml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

let currentMode = 'daily'; // 'daily' | 'weekly' | 'lifetime'
let todayDate = getLocalDateStr();
let currentDate = todayDate;
let currentWeekStart = shiftDateStr(todayDate, -6);
let currentWeekEnd = todayDate;
let pendingDeleteAction = null;

let liveBaseTotal = 0;
let liveSessionStart = 0;
let currentAppName = "";
let isIdle = false;

let priorDaysTotal = 0;
let activeDaysCount = 0;
let overviewData = null;
let statusAvailable = false;

function formatTime(seconds) {
  seconds = Math.max(0, seconds || 0);
  if (seconds < 60) return Math.floor(seconds) + "s";
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  if (h > 0) return `${h}h ${m}m`;
  return `${m}m`;
}

function formatTimeFull(seconds) {
  seconds = Math.max(0, seconds || 0);
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);
  if (h > 0) return `${h}h ${m}m ${s}s`;
  if (m > 0) return `${m}m ${s}s`;
  return `${s}s`;
}

function formatDaysHours(seconds) {
  const totalHours = Math.floor((seconds || 0) / 3600);
  const days = Math.floor(totalHours / 24);
  const hours = totalHours % 24;
  if (days > 0) return `${days}d ${hours}h`;
  return `${hours}h`;
}

function renderTime(seconds, perDay = false) {
  const value = perDay ? formatTime(seconds) : formatTimeFull(seconds);
  const parts = value.split(' ').map(part =>
    '<span class="time-part">' + part.slice(0, -1) + '<span class="time-unit">' + part.slice(-1) + '</span></span>'
  );
  document.getElementById('total-time-display').innerHTML = parts.join(' ') +
    (perDay ? '<span class="unit-suffix">/ day</span>' : '');
}

function formatDateDisplay(dateStr) {
  if (dateStr === todayDate) {
    return "Today · " + parseLocalDate(dateStr).toLocaleDateString('en-US', {
      weekday: 'long', month: 'short', day: 'numeric'
    });
  }
  return parseLocalDate(dateStr).toLocaleDateString('en-US', {
    weekday: 'long', month: 'short', day: 'numeric', year: 'numeric'
  });
}

function formatRangeDisplay(startStr, endStr) {
  const s = parseLocalDate(startStr);
  const e = parseLocalDate(endStr);
  const sFmt = s.toLocaleDateString('en-US', { month: 'short', day: 'numeric' });
  const eFmt = e.toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: 'numeric' });
  if (endStr === todayDate) {
    return `This Week · ${sFmt} – ${eFmt}`;
  }
  return `${sFmt} – ${eFmt}`;
}

function getLiveTodaySeconds() {
  let total = liveBaseTotal;
  if (!isIdle && liveSessionStart > 0) {
    const nowSecs = Date.now() / 1000;
    total += Math.max(0, nowSecs - liveSessionStart);
  }
  return total;
}

function setMode(mode) {
  currentMode = mode;
  ['daily', 'weekly', 'lifetime'].forEach(m => {
    const tab = document.getElementById(`tab-${m}`);
    tab.classList.toggle('active', m === mode);
    tab.setAttribute('aria-pressed', String(m === mode));
  });

  const dateNav = document.getElementById('date-nav');
  dateNav.style.display = (mode === 'lifetime') ? 'none' : 'flex';
  document.getElementById('present-btn').textContent = (mode === 'weekly') ? 'This Week' : 'Today';

  if (mode === 'lifetime') document.getElementById('date-display').textContent = 'All recorded activity';
  refreshActiveMode();
}

async function refreshActiveMode() {
  const freshToday = getLocalDateStr();
  if (freshToday !== todayDate) {
    if (currentDate === todayDate) currentDate = freshToday;
    if (currentWeekEnd === todayDate) currentWeekEnd = freshToday;
    todayDate = freshToday;
  }

  await loadOverview();
  if (currentMode === 'daily') {
    await Promise.all([loadDay(currentDate), loadDailyWeekChart()]);
  } else if (currentMode === 'weekly') {
    await loadWeeklyView(currentWeekEnd);
  } else {
    renderLifetimeView();
  }
}

async function loadStatus() {
  try {
    const res = await fetch('/api/status');
    const data = await res.json();

    statusAvailable = true;
    liveBaseTotal = data.today_base_total ?? data.today_total ?? 0;
    liveSessionStart = data.session_start_time || 0;
    currentAppName = data.current_app || "";
    isIdle = Boolean(data.is_idle);

    const btn = document.getElementById('startup-btn');
    const statusSpan = document.getElementById('startup-status');
    btn.setAttribute('aria-pressed', String(data.startup_enabled));
    if (data.startup_enabled) {
      btn.classList.add('active');
      statusSpan.textContent = 'ON';
    } else {
      btn.classList.remove('active');
      statusSpan.textContent = 'OFF';
    }

    updateLiveTick();
  } catch (e) {
    console.error("Status load failed", e);
  }
}

async function loadOverview() {
  try {
    const res = await fetch('/api/overview');
    overviewData = await res.json();
    priorDaysTotal = overviewData.prior_days_total_seconds || 0;
    activeDaysCount = overviewData.active_days || 0;

    renderSummaryStrip();
    if (currentMode === 'lifetime') {
      renderLifetimeView();
    }
  } catch (e) {
    console.error("Failed to load overview", e);
  }
}

function renderSummaryStrip() {
  if (!overviewData) return;
  const liveToday = getLiveTodaySeconds();
  const lifetime = priorDaysTotal + liveToday;
  const activeDays = Math.max(activeDaysCount, liveToday > 0 ? 1 : 0);
  const dailyAvg = activeDays > 0 ? (lifetime / activeDays) : 0;

  document.getElementById('strip-lifetime').textContent = formatTime(lifetime);
  document.getElementById('strip-lifetime-sub').textContent =
    `${activeDays} active ${activeDays === 1 ? "day" : "days"} recorded`;

  document.getElementById('strip-daily-avg').textContent = formatTime(dailyAvg);
  document.getElementById('strip-daily-sub').textContent =
    activeDays > 0 ? `Across ${activeDays} active days` : 'No records yet';

  const wAvg = overviewData.rolling_7d_daily_avg_seconds || 0;
  const wTotal = overviewData.rolling_7d_total_seconds || 0;
  document.getElementById('strip-weekly-daily-avg').textContent = formatTime(wAvg);
  document.getElementById('strip-weekly-sub').textContent =
    `${formatTime(wTotal)} in the last 7 days`;
}

function setHeroDelta(currentVal, baselineVal, label) {
  const el = document.getElementById('hero-delta');
  if (!baselineVal || baselineVal <= 0 || currentVal <= 0) {
    el.style.display = 'none';
    return;
  }
  const pct = ((currentVal - baselineVal) / baselineVal) * 100;
  const sign = pct >= 0 ? '+' : '';
  el.className = 'delta-pill ' + (pct > 5 ? 'up' : (pct < -5 ? 'down' : ''));
  el.textContent = `${sign}${Math.round(pct)}% ${label}`;
  el.style.display = 'inline-block';
}

async function loadDay(dateStr) {
  if (currentMode !== 'daily') return;
  document.getElementById('date-display').textContent = formatDateDisplay(dateStr);
  document.getElementById('next-btn').disabled = (dateStr >= todayDate);

  document.getElementById('hero-title').textContent =
    dateStr === todayDate ? "TODAY'S SCREEN TIME" : "DAILY SCREEN TIME";
  document.getElementById('lifetime-subgrid').style.display = 'none';
  document.getElementById('breakdown-title').textContent = 'App breakdown';

  try {
    const res = await fetch(`/api/day?date=${dateStr}`);
    const data = await res.json();
    if (currentMode !== 'daily' || currentDate !== dateStr) return;

    const avgBaseline = overviewData ? overviewData.daily_avg_active_seconds : 0;

    if (dateStr !== todayDate) {
      renderTime(data.total);
      document.getElementById('current-app-pill').style.display = 'none';
      document.getElementById('hero-subline').style.display = 'flex';
      document.getElementById('hero-subline').textContent =
        avgBaseline > 0 ? `All-time daily avg: ${formatTime(avgBaseline)} / day` : '';
      setHeroDelta(data.total, avgBaseline, 'vs daily avg');
    } else {
      document.getElementById('current-app-pill').style.display = 'flex';
      document.getElementById('hero-subline').style.display = 'none';
      updateLiveTick();
    }

    renderApps(data.breakdown || [], 'daily', dateStr);
  } catch (e) {
    console.error("Failed to load day data", e);
  }
}

async function loadDailyWeekChart() {
  if (currentMode !== 'daily') return;
  try {
    const res = await fetch(`/api/week?end_date=${todayDate}`);
    const week = await res.json();
    if (currentMode !== 'daily') return;

    document.getElementById('chart-title').textContent = 'Last 7 days';
    document.getElementById('chart-meta').innerHTML =
      `Avg: <strong>${formatTime(week.daily_avg_seconds)}/day</strong> · Total: ${formatTime(week.total_seconds)}`;

    renderBarChart({
      items: (week.days || []).map(d => ({
        key: d.date,
        label: d.day,
        seconds: d.seconds,
        isToday: d.date === todayDate,
        isSelected: d.date === currentDate,
        tooltip: `${d.date}: ${formatTimeFull(d.seconds)}`
      })),
      avgLineValue: week.daily_avg_seconds,
      avgLabel: `avg ${formatTime(week.daily_avg_seconds)}`,
      compactLabels: false,
      onSelect: (key) => {
        currentDate = key;
        loadDay(currentDate);
        loadDailyWeekChart();
      }
    });
  } catch (e) {
    console.error("Failed to load weekly chart", e);
  }
}

async function loadWeeklyView(endDateStr) {
  if (currentMode !== 'weekly') return;
  document.getElementById('next-btn').disabled = (endDateStr >= todayDate);
  document.getElementById('hero-title').textContent = 'WEEKLY DAILY AVERAGE';
  document.getElementById('current-app-pill').style.display = 'none';
  document.getElementById('lifetime-subgrid').style.display = 'none';
  document.getElementById('hero-subline').style.display = 'flex';
  document.getElementById('breakdown-title').textContent = 'Weekly app breakdown';

  try {
    const res = await fetch(`/api/week?end_date=${endDateStr}`);
    const week = await res.json();
    if (currentMode !== 'weekly' || currentWeekEnd !== endDateStr) return;

    currentWeekStart = week.start_date;
    document.getElementById('date-display').textContent =
      formatRangeDisplay(week.start_date, week.end_date);

    renderTime(week.daily_avg_seconds, true);

    const activeNote = week.active_days > 0 && week.active_days < 7
      ? ` · ${formatTime(week.active_daily_avg_seconds)}/active day (${week.active_days}/7 days)`
      : ` · ${week.active_days} of 7 active days`;
    document.getElementById('hero-subline').textContent =
      `Week Total: ${formatTime(week.total_seconds)}${activeNote}`;

    setHeroDelta(week.total_seconds, week.prev_week_total_seconds, 'vs prior 7d');

    document.getElementById('chart-title').textContent = 'Daily activity';
    document.getElementById('chart-meta').innerHTML =
      `Avg: <strong>${formatTime(week.daily_avg_seconds)}/day</strong> · Total: ${formatTime(week.total_seconds)}`;

    renderBarChart({
      items: (week.days || []).map(d => ({
        key: d.date,
        label: d.day,
        seconds: d.seconds,
        isToday: d.date === todayDate,
        isSelected: false,
        tooltip: `Click to view ${d.date} (${formatTimeFull(d.seconds)})`
      })),
      avgLineValue: week.daily_avg_seconds,
      avgLabel: `avg ${formatTime(week.daily_avg_seconds)}`,
      compactLabels: false,
      onSelect: (key) => {
        currentDate = key;
        setMode('daily');
      }
    });

    renderApps(week.breakdown || [], 'weekly', week.end_date);
  } catch (e) {
    console.error("Failed to load weekly view", e);
  }
}

function renderLifetimeView() {
  if (currentMode !== 'lifetime' || !overviewData) return;

  const liveToday = getLiveTodaySeconds();
  const lifetime = priorDaysTotal + liveToday;
  const activeDays = Math.max(activeDaysCount, liveToday > 0 ? 1 : 0);
  const activeDailyAvg = activeDays > 0 ? (lifetime / activeDays) : 0;
  const calDays = overviewData.calendar_days || 0;
  const calDailyAvg = calDays > 0 ? (lifetime / calDays) : 0;
  const activeWeeks = overviewData.active_weeks || 0;
  const weeklyAvg = activeWeeks > 0 ? (lifetime / activeWeeks) : 0;

  document.getElementById('hero-title').textContent = 'TOTAL ACCUMULATED SCREEN TIME';
  const deltaEl = document.getElementById('hero-delta');
  if (overviewData.first_date) {
    const firstFmt = parseLocalDate(overviewData.first_date).toLocaleDateString('en-US', {
      month: 'short', day: 'numeric', year: 'numeric'
    });
    deltaEl.className = 'delta-pill';
    deltaEl.textContent = `Since ${firstFmt}`;
    deltaEl.style.display = 'inline-block';
  } else {
    deltaEl.style.display = 'none';
  }

  renderTime(lifetime);
  document.getElementById('current-app-pill').style.display = 'none';
  document.getElementById('hero-subline').style.display = 'flex';
  const peak = overviewData.peak_day;
  const peakText = peak
    ? ` · Peak day: ${formatTime(peak.seconds)} (${parseLocalDate(peak.date).toLocaleDateString('en-US', { month: 'short', day: 'numeric' })})`
    : '';
  document.getElementById('hero-subline').textContent =
    `${formatDaysHours(lifetime)} cumulative screen time${peakText}`;

  document.getElementById('lifetime-subgrid').style.display = 'grid';
  document.getElementById('lt-active-daily-avg').textContent = formatTime(activeDailyAvg);
  document.getElementById('lt-active-days-hint').textContent = `${activeDays} active days`;
  document.getElementById('lt-calendar-daily-avg').textContent = formatTime(calDailyAvg);
  document.getElementById('lt-calendar-days-hint').textContent = `${calDays} days span`;
  document.getElementById('lt-weekly-avg').textContent = formatTime(weeklyAvg);
  document.getElementById('lt-active-weeks-hint').textContent = `${activeWeeks} active wks`;

  const weeks = overviewData.recent_weeks || [];
  document.getElementById('chart-title').textContent = 'Last 12 weeks';


  const nonZeroWeeks = weeks.filter(w => w.total_seconds > 0);
  const trendAvg = nonZeroWeeks.length
    ? nonZeroWeeks.reduce((acc, w) => acc + w.total_seconds, 0) / nonZeroWeeks.length
    : 0;

  document.getElementById('chart-meta').textContent = 'Active-week average · ' + formatTime(trendAvg) + '/wk';
  renderBarChart({
    items: weeks.map((w, idx) => ({
      key: w.week_end,
      label: w.label,
      seconds: w.total_seconds,
      isToday: idx === weeks.length - 1,
      isSelected: false,
      tooltip: `${w.week_start} to ${w.week_end}: ${formatTime(w.total_seconds)} (${formatTime(w.daily_avg_seconds)}/day)`
    })),
    avgLineValue: trendAvg,
    avgLabel: `avg ${formatTime(trendAvg)}/wk`,
    compactLabels: true,
    onSelect: (weekEnd) => {
      currentWeekEnd = weekEnd;
      setMode('weekly');
    }
  });

  document.getElementById('breakdown-title').textContent = 'Most-used apps';
  renderApps(overviewData.lifetime_breakdown || [], 'lifetime', '');
}

function renderBarChart({ items, avgLineValue, avgLabel, compactLabels, onSelect }) {
  const container = document.getElementById('chart-container');
  const focusedKey = container.contains(document.activeElement) ? document.activeElement.dataset.key : null;
  container.replaceChildren();
  container.classList.toggle('dense', compactLabels);
  if (!items.length) return;

  const maxVal = Math.max(...items.map(d => d.seconds), avgLineValue || 0, 1);
  const cols = `repeat(${items.length}, minmax(0, 1fr))`;

  const topRow = document.createElement('div');
  topRow.className = 'chart-top-labels';
  topRow.style.gridTemplateColumns = cols;

  const plotRow = document.createElement('div');
  plotRow.className = 'chart-plot';
  plotRow.style.gridTemplateColumns = cols;

  const bottomRow = document.createElement('div');
  bottomRow.className = 'chart-bottom-labels';
  bottomRow.style.gridTemplateColumns = cols;

  items.forEach(item => {
    const t = document.createElement('div');
    t.className = 'chart-time';
    t.textContent = item.seconds > 0 ? formatTime(item.seconds) : '';
    topRow.appendChild(t);

    const bg = document.createElement('button');
    bg.dataset.key = item.key;
    bg.setAttribute('aria-label', item.tooltip);
    bg.className = `chart-bar-bg ${item.isToday ? 'is-today' : ''} ${item.isSelected ? 'is-selected' : ''}`;
    bg.title = item.tooltip || '';
    bg.onclick = () => onSelect(item.key);

    const pct = item.seconds > 0 ? Math.max((item.seconds / maxVal) * 100, 4) : 0;
    const fill = document.createElement('div');
    fill.className = 'chart-bar-fill';
    fill.style.height = `${pct}%`;
    if (item.seconds === 0) fill.style.opacity = '0.25';
    bg.appendChild(fill);
    plotRow.appendChild(bg);

    const lbl = document.createElement('div');
    lbl.className = `chart-day ${item.isToday ? 'is-today' : ''} ${compactLabels ? 'compact' : ''}`;
    lbl.textContent = item.label;
    lbl.onclick = () => onSelect(item.key);
    bottomRow.appendChild(lbl);
  });

  if (avgLineValue > 0) {
    const avgPct = Math.min(Math.max((avgLineValue / maxVal) * 100, 3), 98);
    const avgLine = document.createElement('div');
    avgLine.className = 'chart-avg-line';
    avgLine.style.bottom = `${avgPct}%`;
    avgLine.title = avgLabel;
    plotRow.appendChild(avgLine);
  }

  container.appendChild(topRow);
  container.appendChild(plotRow);
  container.appendChild(bottomRow);
  if (focusedKey) Array.from(plotRow.children).find(bar => bar.dataset.key === focusedKey)?.focus({preventScroll: true});
}

async function loadDetails(drawer, mode, date, name) {
  const daily = mode === 'daily';
  const query = new URLSearchParams({[daily ? 'date' : 'end_date']: date, app: name});
  drawer.textContent = 'Loading details…';
  try {
    const res = await fetch((daily ? '/api/sessions?' : '/api/week/app?') + query.toString());
    if (!res.ok) throw Error('Details unavailable');
    const data = await res.json();
    const entries = daily ? data : data.filter(day => day.seconds > 0);
    drawer.replaceChildren();
    entries.forEach(entry => {
      const item = document.createElement('div');
      item.className = 'session-item';
      const titleEl = document.createElement('span');
      titleEl.className = 'session-title';
      titleEl.textContent = daily ? (entry.title || 'Active window') : entry.day;
      const durEl = document.createElement('span');
      durEl.textContent = formatTimeFull(daily ? entry.duration : entry.seconds);
      item.appendChild(titleEl);
      item.appendChild(durEl);
      if (daily) {
        const rangeEl = document.createElement('span');
        rangeEl.className = 'session-range';
        rangeEl.textContent = `${entry.start} – ${entry.end}`;
        item.appendChild(rangeEl);
        if (entry.id != null) {
          const delBtn = document.createElement('button');
          delBtn.type = 'button';
          delBtn.className = 'session-delete-btn';
          delBtn.title = 'Delete this session';
          delBtn.setAttribute('aria-label', 'Delete this session');
          delBtn.innerHTML = '<svg class="icon" aria-hidden="true"><use href="#trash"/></svg>';
          delBtn.addEventListener('click', (ev) => {
            ev.preventDefault();
            ev.stopPropagation();
            openConfirmDialog(
              'Delete session?',
              `Remove "${entry.title || name}" (${entry.start} – ${entry.end}, ${formatTimeFull(entry.duration)}) from ${date}?`,
              async () => {
                await postDelete('/api/delete/session', { id: entry.id });
              }
            );
          });
          item.appendChild(delBtn);
        }
      }
      drawer.appendChild(item);
    });
    if (!entries.length) drawer.textContent = daily ? 'No session details available.' : 'No daily entries recorded.';
  } catch {
    drawer.textContent = 'Couldn’t load details. Close and reopen to retry.';
  }
}

function renderApps(apps, mode, date) {
  const list = document.getElementById('app-list');
  document.getElementById('app-count').textContent =
    (mode === 'lifetime' && apps.length ? 'Top ' : '') + apps.length + (apps.length === 1 ? ' app' : ' apps');
  const period = mode + date;
  const previous = new Map();
  if (list.dataset.period === period) {
    for (const row of list.querySelectorAll('.app-row')) previous.set(row.dataset.app, row);
  }
  list.dataset.period = period;
  if (!apps.length) {
    const label = {daily: 'for this day', weekly: 'for this week', lifetime: 'yet'}[mode];
    list.innerHTML = '<p class="empty">No screen time recorded ' + label + '.</p>';
    return;
  }
  list.querySelector('.empty')?.remove();
  apps.forEach((app, index) => {
    const expandable = mode !== 'lifetime';
    let row = previous.get(app.name);
    if (!row) {
      row = document.createElement(expandable ? 'details' : 'div');
      row.className = 'app-row';
      row.dataset.app = app.name;
      const summary = document.createElement(expandable ? 'summary' : 'div');
      summary.className = 'app-summary';
      row.appendChild(summary);
      if (expandable) {
        const drawer = document.createElement('div');
        drawer.className = 'session-drawer';
        row.appendChild(drawer);
        row.ontoggle = () => { if (row.open) loadDetails(drawer, mode, date, app.name); };
      }
    }
    row.style.setProperty('--app-color', /^#[0-9a-f]{6}$/i.test(app.color) ? app.color : '#c9b691');
    const pct = Math.max(0, Math.min(100, app.percentage || 0));
    const avg = mode === 'daily' ? '' : '<small>' + formatTime(app.daily_avg_seconds) +
      (expandable ? '/day' : '/active day') + '</small>';
    row.firstElementChild.innerHTML = `
      <span class="app-icon" aria-hidden="true">${escapeHtml(Array.from(app.name)[0]?.toUpperCase())}</span>
      <span class="app-name" title="${escapeHtml(app.name)}">${escapeHtml(app.name)}<small class="mobile-category">${escapeHtml(app.category)}</small></span>
      <span class="category">${escapeHtml(app.category)}</span>
      <span class="share"><span class="track"><i style="width:${pct}%"></i></span>${pct.toFixed(1)}%</span>
      <span class="duration">${formatTime(app.seconds)}${avg}</span>
      ${expandable ? '<i class="disclose" aria-hidden="true"></i>' : ''}
      <button type="button" class="row-delete-btn" title="Delete ${escapeHtml(app.name)}" aria-label="Delete ${escapeHtml(app.name)}">
        <svg class="icon" aria-hidden="true"><use href="#trash"/></svg>
      </button>`;
    const delBtn = row.firstElementChild.querySelector('.row-delete-btn');
    delBtn.addEventListener('click', (ev) => {
      ev.preventDefault();
      ev.stopPropagation();
      const scope = mode === 'daily'
        ? date
        : (mode === 'weekly' ? `${currentWeekStart} to ${date}` : 'all recorded history');
      const payload = mode === 'daily'
        ? { app: app.name, mode: 'daily', date }
        : (mode === 'weekly'
          ? { app: app.name, mode: 'weekly', start_date: currentWeekStart, end_date: date }
          : { app: app.name, mode: 'lifetime' });
      openConfirmDialog(
        `Delete "${app.name}"?`,
        `Remove all recorded time for "${app.name}" (${formatTime(app.seconds)}) from ${scope}?`,
        async () => {
          await postDelete('/api/delete/app', payload);
        }
      );
    });
    if (list.children[index] !== row) list.insertBefore(row, list.children[index] || null);
  });
  while (list.children.length > apps.length) list.lastElementChild.remove();
}

async function postDelete(endpoint, payload) {
  const res = await fetch(endpoint, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) throw new Error(data.error || 'Delete failed');
  return data;
}

function openConfirmDialog(title, body, action) {
  pendingDeleteAction = action;
  document.getElementById('confirm-title').textContent = title;
  document.getElementById('confirm-body').textContent = body;
  const btn = document.getElementById('confirm-delete-btn');
  btn.disabled = false;
  btn.textContent = 'Delete';
  const dialog = document.getElementById('confirm-dialog');
  if (!dialog.open) dialog.showModal();
}

function closeConfirmDialog() {
  pendingDeleteAction = null;
  const dialog = document.getElementById('confirm-dialog');
  if (dialog.open) dialog.close();
}

async function executePendingDelete() {
  if (!pendingDeleteAction) return;
  const btn = document.getElementById('confirm-delete-btn');
  btn.disabled = true;
  btn.textContent = 'Deleting…';
  try {
    await pendingDeleteAction();
    closeConfirmDialog();
    await Promise.all([loadStatus(), refreshActiveMode()]);
    if (currentMode === 'daily') {
      document.querySelectorAll('#app-list details.app-row[open]').forEach(row => {
        const drawer = row.querySelector('.session-drawer');
        if (drawer) loadDetails(drawer, 'daily', currentDate, row.dataset.app);
      });
    }
  } catch (e) {
    document.getElementById('confirm-body').textContent = `Could not delete: ${e.message}`;
    btn.disabled = false;
    btn.textContent = 'Delete';
  }
}

function toDatetimeLocalValue(d) {
  const pad = n => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}T${pad(d.getHours())}:${pad(d.getMinutes())}`;
}

function openDeleteRangeDialog() {
  applyRangePreset('30m');
  const dialog = document.getElementById('range-dialog');
  if (!dialog.open) dialog.showModal();
}

function closeRangeDialog() {
  const dialog = document.getElementById('range-dialog');
  if (dialog.open) dialog.close();
}

function applyRangePreset(preset) {
  const now = new Date();
  let start, end = now;
  if (preset === '15m') {
    start = new Date(now.getTime() - 15 * 60 * 1000);
  } else if (preset === '30m') {
    start = new Date(now.getTime() - 30 * 60 * 1000);
  } else if (preset === '1h') {
    start = new Date(now.getTime() - 60 * 60 * 1000);
  } else {
    const base = parseLocalDate(currentMode === 'daily' ? currentDate : todayDate);
    start = new Date(base.getFullYear(), base.getMonth(), base.getDate(), 0, 0);
    end = new Date(base.getFullYear(), base.getMonth(), base.getDate(), 23, 59);
  }
  document.getElementById('range-start').value = toDatetimeLocalValue(start);
  document.getElementById('range-end').value = toDatetimeLocalValue(end);
  previewDeleteRange();
}

function getRangePayload(dryRun) {
  const sVal = document.getElementById('range-start').value;
  const eVal = document.getElementById('range-end').value;
  if (!sVal || !eVal) return null;
  const sMs = new Date(sVal).getTime();
  const eMs = new Date(eVal).getTime();
  if (!Number.isFinite(sMs) || !Number.isFinite(eMs) || eMs < sMs) return null;
  return {
    start_ts: sMs / 1000,
    end_ts: (eMs / 1000) + 59.999,
    browsers_only: document.getElementById('range-browsers-only').checked,
    dry_run: dryRun,
  };
}

async function previewDeleteRange() {
  const preview = document.getElementById('range-preview');
  const btn = document.getElementById('range-delete-confirm-btn');
  const payload = getRangePayload(true);
  if (!payload) {
    preview.textContent = 'Pick a valid start and end time.';
    btn.disabled = true;
    return;
  }
  preview.textContent = 'Counting matching entries…';
  btn.disabled = true;
  try {
    const data = await postDelete('/api/delete/range', payload);
    if (data.deleted_sessions > 0) {
      const label = data.deleted_sessions === 1 ? 'session' : 'sessions';
      preview.textContent = `Will delete ${data.deleted_sessions} ${label} (${formatTimeFull(data.deleted_seconds)}) across ${data.affected_dates} ${data.affected_dates === 1 ? 'day' : 'days'}.`;
      btn.disabled = false;
    } else {
      preview.textContent = 'No matching entries in this time range.';
      btn.disabled = true;
    }
  } catch (e) {
    preview.textContent = `Preview failed: ${e.message}`;
    btn.disabled = true;
  }
}

async function executeDeleteRange() {
  const payload = getRangePayload(false);
  if (!payload) return;
  const btn = document.getElementById('range-delete-confirm-btn');
  const preview = document.getElementById('range-preview');
  btn.disabled = true;
  btn.textContent = 'Deleting…';
  try {
    await postDelete('/api/delete/range', payload);
    closeRangeDialog();
    await Promise.all([loadStatus(), refreshActiveMode()]);
  } catch (e) {
    preview.textContent = `Could not delete: ${e.message}`;
    btn.disabled = false;
  } finally {
    btn.textContent = 'Delete entries';
  }
}

function updateLiveTick() {
  const total = getLiveTodaySeconds();

  if (overviewData) {
    renderSummaryStrip();
  }

  if (currentMode === 'lifetime' && overviewData) {
    renderTime(priorDaysTotal + total);
    return;
  }

  if (currentMode !== 'daily' || currentDate !== todayDate) return;

  if (!statusAvailable) return;
  const dotEl = document.getElementById('live-dot');
  if (isIdle) {
    dotEl.classList.add('idle');
    document.getElementById('current-app-text').textContent = 'Idle · Tracking paused';
  } else {
    dotEl.classList.remove('idle');
    if (liveSessionStart > 0 && currentAppName) {
      const elapsed = Math.max(0, (Date.now() / 1000) - liveSessionStart);
      document.getElementById('current-app-text').textContent =
        `${currentAppName} · ${formatTimeFull(elapsed)}`;
    } else {
      document.getElementById('current-app-text').textContent = 'Tracking active...';
    }
  }

  renderTime(total);
  if (overviewData && overviewData.daily_avg_active_seconds > 0) {
    setHeroDelta(total, overviewData.daily_avg_active_seconds, 'vs daily avg');
  }
}

function changePeriod(delta) {
  if (currentMode === 'daily') {
    const nextStr = shiftDateStr(currentDate, delta);
    if (nextStr > todayDate) return;
    currentDate = nextStr;
    loadDay(currentDate);
    loadDailyWeekChart();
  } else if (currentMode === 'weekly') {
    const nextEnd = shiftDateStr(currentWeekEnd, delta * 7);
    if (nextEnd > todayDate) return;
    currentWeekEnd = nextEnd;
    loadWeeklyView(currentWeekEnd);
  }
}

function goToPresent() {
  if (currentMode === 'daily') {
    currentDate = todayDate;
    loadDay(currentDate);
    loadDailyWeekChart();
  } else if (currentMode === 'weekly') {
    currentWeekEnd = todayDate;
    loadWeeklyView(currentWeekEnd);
  }
}

async function toggleStartup() {
  try {
    const res = await fetch('/api/startup/toggle', { method: 'POST' });
    const data = await res.json();
    const btn = document.getElementById('startup-btn');
    const statusSpan = document.getElementById('startup-status');
    btn.setAttribute('aria-pressed', String(data.enabled));
    if (data.enabled) {
      btn.classList.add('active');
      statusSpan.textContent = 'ON';
    } else {
      btn.classList.remove('active');
      statusSpan.textContent = 'OFF';
    }
  } catch (e) {
    console.error("Failed to toggle startup", e);
  }
}

// A copper wire torus, projected and depth-sorted once per canvas resize.
function drawOrbit() {
  const canvas = document.getElementById('orbit');
  const {width, height} = canvas.getBoundingClientRect();
  if (!width || !height) return;
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  canvas.width = Math.round(width * dpr);
  canvas.height = Math.round(height * dpr);
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  const scale = Math.min(width * .345, height * .33);
  ctx.translate(width * .54, height * .50);
  ctx.rotate(-.52);
  const tau = Math.PI * 2;
  function project(u, v) {
    const tube = .38 + .065 * Math.sin(3 * u + .65);
    const radius = .91 + tube * Math.cos(v);
    const x = radius * Math.cos(u);
    const y = radius * Math.sin(u);
    const z = tube * Math.sin(v) + .13 * Math.sin(2 * u);
    return {x: x * scale, y: (.53 * y - .85 * z) * scale, depth: .85 * y + .53 * z};
  }
  ctx.lineWidth = .65;
  ctx.strokeStyle = 'rgba(255,183,116,.22)';
  [1.55, 1.64].forEach(radius => {
    ctx.beginPath();
    ctx.ellipse(0, 0, radius * scale, radius * scale * .54, 0, 0, tau);
    ctx.stroke();
  });
  for (let tick = 0; tick < 96; tick++) {
    const angle = tau * tick / 96;
    const end = tick % 8 === 0 ? 1.70 : 1.66;
    ctx.beginPath();
    ctx.moveTo(1.64 * scale * Math.cos(angle), 1.64 * scale * .54 * Math.sin(angle));
    ctx.lineTo(end * scale * Math.cos(angle), end * scale * .54 * Math.sin(angle));
    ctx.stroke();
  }
  const faces = [];
  const rings = 106, sides = 34;
  const mesh = Array.from({length: rings}, (_, ring) =>
    Array.from({length: sides}, (_, side) => project(ring * tau / rings, side * tau / sides)));
  for (let ring = 0; ring < rings; ring++) {
    for (let side = 0; side < sides; side++) {
      const nextRing = (ring + 1) % rings, nextSide = (side + 1) % sides;
      const points = [mesh[ring][side], mesh[ring][nextSide], mesh[nextRing][nextSide], mesh[nextRing][side]];
      const u = ring * tau / rings, v = side * tau / sides;
      const light = Math.max(0, .5 + .5 * (Math.cos(v) * Math.cos(u + 1.4) * .65 + Math.sin(v) * .75));
      faces.push({points, light, depth: points.reduce((sum, p) => sum + p.depth, 0) / 4});
    }
  }
  faces.sort((a, b) => a.depth - b.depth);
  faces.forEach(({points, light}) => {
    ctx.beginPath();
    ctx.moveTo(points[0].x, points[0].y);
    for (let i = 1; i < 4; i++) ctx.lineTo(points[i].x, points[i].y);
    ctx.closePath();
    ctx.fillStyle = 'hsl(23 46% ' + (8 + light * 15) + '%)';
    ctx.fill();
    ctx.beginPath();
    ctx.moveTo(points[0].x, points[0].y);
    ctx.lineTo(points[1].x, points[1].y);
    ctx.lineWidth = Math.max(.72, scale / 80);
    ctx.strokeStyle = 'hsl(' + (17 + light * 13) + ' 91% ' + (19 + light * 62) + '%)';
    ctx.stroke();
  });
}

new ResizeObserver(drawOrbit).observe(document.getElementById('orbit'));

// Initialize
loadStatus();
refreshActiveMode();

// 1-second local tick for counters
setInterval(updateLiveTick, 1000);

// 10-second background sync
setInterval(() => {
  loadStatus();
  if (currentMode === 'daily' && currentDate === todayDate) {
    loadOverview();
    loadDay(currentDate);
    loadDailyWeekChart();
  } else if (currentMode === 'weekly' && currentWeekEnd === todayDate) {
    loadOverview();
    loadWeeklyView(currentWeekEnd);
  } else if (currentMode === 'lifetime') {
    loadOverview();
  }
}, 10000);
