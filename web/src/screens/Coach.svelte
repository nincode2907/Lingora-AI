<script>
  /**
   * Lingora Coach (#/ai): trạng thái kết nối codex-server (chỉ hỏi /health, không gọi AI), số việc
   * theo trạng thái, các việc gần nhất kèm model, effort, thời gian gọi, lỗi và nút «Thử lại», và cài
   * đặt model/effort (model và effort chung, effort riêng theo loại việc). Đổi cài đặt chỉ áp dụng cho việc chạy sau;
   * việc đã xong giữ nguyên.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import {
    REASONING_HINTS,
    STATUS_LABELS,
    canRetry,
    formatDuration,
    groupByKind,
    kindLabel,
    modelLine,
    overridesByKind,
    settingsPayload,
    statusLabel,
  } from '../coach.js';

  let { status = '' } = $props();

  /** Tự làm mới hàng đợi và kết nối khi đang mở màn. */
  const REFRESH_MS = 10_000;

  const jobsPath = (s) => `/ai/jobs${s ? `?status=${encodeURIComponent(s)}` : ''}`;
  // Có số cũ trong bộ nhớ thì hiện ngay, không phát lại hiệu ứng vào màn.
  const cachedJobs = peek(jobsPath(status));
  const cachedSettings = peek('/ai/settings');
  const rv = cachedJobs ? '' : 'reveal';

  let health = $state(peek('/ai/health') ?? null);
  let jobs = $state(cachedJobs ?? null);
  let options = $state(null);
  let model = $state('');
  let reasoning = $state('');
  let byKind = $state({});
  let error = $state('');
  let queueError = $state('');
  let notice = $state('');
  let saving = $state(false);
  let retrying = $state(0);
  // Danh sách dài thì chỉ hiện một phần đầu, bấm để hiện thêm.
  const PAGE = 8;
  let shown = $state(PAGE);

  /** Bộ lọc: mã trạng thái rỗng là «Tất cả». */
  const filters = [
    ['', 'Tất cả'],
    ['pending', STATUS_LABELS.pending],
    ['running', STATUS_LABELS.running],
    ['done', STATUS_LABELS.done],
    ['failed', STATUS_LABELS.failed],
  ];

  /** Chỉ nhận kết quả của lần tải mới nhất (đổi bộ lọc nhanh không để kết quả cũ đè lên). */
  let loadSeq = 0;

  async function loadQueue() {
    const seq = ++loadSeq;
    try {
      const [h, j] = await Promise.all([api.aiHealth(), api.aiJobs(status)]);
      if (seq !== loadSeq) return;
      health = h;
      jobs = j;
      queueError = '';
    } catch (e) {
      if (seq !== loadSeq) return;
      queueError = e.message;
    }
  }

  function applySettings(view) {
    options = view;
    model = view.settings.model;
    reasoning = view.settings.reasoning;
    const loaded = overridesByKind(view.settings);
    const all = {};
    for (const k of view.kinds) all[k] = loaded[k] ?? '';
    byKind = all;
  }

  if (cachedSettings) applySettings(cachedSettings);

  // Đổi bộ lọc chỉ tải lại danh sách việc; màn hình giữ nguyên nên bản nháp cài đặt chưa lưu không mất.
  $effect(() => {
    status;
    shown = PAGE;
    loadQueue();
  });

  onMount(() => {
    api.aiSettings().then(applySettings, (e) => (error = e.message));
    const timer = setInterval(loadQueue, REFRESH_MS);
    return () => clearInterval(timer);
  });

  async function save() {
    saving = true;
    error = '';
    notice = '';
    try {
      applySettings(await api.saveAiSettings(settingsPayload(model, reasoning, byKind)));
      notice = 'Đã lưu. Việc chạy sau dùng cài đặt mới; việc đã xong giữ nguyên (bấm «Soạn lại» ở từng mục nếu muốn soạn lại).';
    } catch (e) {
      error = e.message;
    } finally {
      saving = false;
    }
  }

  async function retry(id) {
    retrying = id;
    error = '';
    try {
      await api.retryJob(id);
      await loadQueue();
    } catch (e) {
      error = e.message;
    } finally {
      retrying = 0;
    }
  }

  function when(ts) {
    return ts ? new Date(ts).toLocaleString('vi-VN', { dateStyle: 'short', timeStyle: 'short' }) : '';
  }

  const customCount = $derived(Object.values(byKind).filter(Boolean).length);
  const filterIndex = $derived(Math.max(0, filters.findIndex(([code]) => code === status)));
  const countOf = (code) => (jobs ? (code ? jobs.counts[code] : Object.values(jobs.counts).reduce((a, b) => a + b, 0)) : 0);
  // Màu huy hiệu theo trạng thái việc.
  const badgeOf = (st) => (st === 'done' ? 'ok' : st === 'failed' ? 'bad' : st === 'running' ? 'run' : '');
</script>

<header class="page-head">
  <div>
    <h1>{brand.features.coach}</h1>
    <p>AI chạy ở nền qua codex-server; ôn và học nội dung đã lưu không phụ thuộc vào đây.</p>
  </div>
  <!-- Tình trạng kết nối: một viên thuốc có chấm màu. -->
  {#if !health}
    <span class="skeleton pill-sk" aria-label="Đang kiểm kết nối"></span>
  {:else if !health.configured}
    <span class="pill off"><span class="dot"></span>Chưa nối codex-server</span>
  {:else if health.ok}
    <span class="pill on"><span class="dot"></span>codex-server đang chạy</span>
  {:else}
    <span class="pill bad"><span class="dot"></span>codex-server không trả lời</span>
  {/if}
</header>

{#if health}
  <p class="health-note muted small">
    {#if !health.configured}
      Chưa đặt <code>CODEX_SERVER_URL</code>: việc AI chỉ xếp hàng, chạy khi nối.
    {:else if health.ok}
      Đang xử lý {health.active_requests ?? 0} · đang chờ {health.queued_requests ?? 0} (của mọi app dùng chung).
    {:else}
      {health.error ?? 'codex-server không trả lời'}. Việc AI giữ trong hàng đợi và tự thử lại sau 15 phút.
    {/if}
  </p>
{/if}

{#if error}<p class="error">{error}</p>{/if}
{#if queueError}<p class="error">{queueError}</p>{/if}

<div class="layout-main-side">
  <!-- Cột chính: bộ lọc kèm số việc, danh sách việc gần nhất. -->
  <section class="card {rv}">
    <div class="row between head-row">
      <h2>Việc gần nhất</h2>
      {#if jobs}<span class="muted small">{jobs.recent.length} việc đang hiện</span>{/if}
    </div>

    <div class="seg" role="tablist" aria-label="Lọc theo trạng thái" style="--n: {filters.length}; --idx: {filterIndex}">
      {#each filters as [code, label] (code)}
        <a
          role="tab"
          aria-selected={code === status}
          class:on={code === status}
          class:danger={code === 'failed' && jobs && jobs.counts.failed > 0}
          href={code ? `#/ai/${code}` : '#/ai'}
        >
          <strong>{jobs ? countOf(code) : '–'}</strong>
          <span>{label}</span>
        </a>
      {/each}
    </div>

    {#if !jobs}
      <div class="stack" aria-busy="true" aria-label="Đang tải">
        {#each [0, 1, 2, 3] as n (n)}
          <div class="skeleton" style="height: 64px; border-radius: 12px"></div>
        {/each}
      </div>
    {:else if jobs.recent.length === 0}
      <div class="empty">
        <p>Không có việc nào{status ? ` ở trạng thái «${STATUS_LABELS[status]}»` : ''}.</p>
      </div>
    {:else}
      <ul class="list jobs">
        {#each jobs.recent.slice(0, shown) as j (j.id)}
          <li class="job">
            <div class="row between">
              <strong>{kindLabel(j.kind)}</strong>
              <span class="badge {badgeOf(j.status)}">{#if j.status === 'running'}<span class="spark"></span>{/if}{statusLabel(j)}</span>
            </div>
            <p class="muted small meta">
              <span class="mono">{j.input_key}</span> · {when(j.updated_at)}
              {#if j.attempts > 1}· thử {j.attempts} lần{/if}
            </p>
            {#if modelLine(j) || j.duration_ms !== null}
              <p class="small meta">
                {#if modelLine(j)}<span class="mono">{modelLine(j)}</span>{:else}<span class="muted">chưa ghi model</span>{/if}
                · {formatDuration(j.duration_ms)}
              </p>
            {/if}
            {#if j.error}
              <details class="err">
                <summary>{j.error.length > 90 ? `${j.error.slice(0, 90)}…` : j.error}</summary>
                <p class="small">{j.error}</p>
              </details>
            {/if}
            {#if canRetry(j)}
              <button class="btn soft sm" type="button" disabled={retrying === j.id} onclick={() => retry(j.id)}>
                {retrying === j.id ? 'Đang đặt lại…' : 'Thử lại'}
              </button>
            {/if}
          </li>
        {/each}
      </ul>
      {#if jobs.recent.length > shown}
        <div class="more">
          <button class="btn soft sm" type="button" onclick={() => (shown += PAGE)}>Hiện thêm {Math.min(PAGE, jobs.recent.length - shown)} việc</button>
        </div>
      {/if}

      <details class="by-kind">
        <summary>Theo loại việc</summary>
        <div class="table-wrap">
          <table>
            <thead>
              <tr><th>Loại việc</th><th class="num">Xong</th><th class="num">Lỗi</th><th class="num">Thời gian TB</th></tr>
            </thead>
            <tbody>
              {#each groupByKind(jobs.recent) as g (g.kind)}
                <tr>
                  <td>{kindLabel(g.kind)}</td>
                  <td class="num">{g.done}/{g.total}</td>
                  <td class="num">{g.failed}</td>
                  <td class="num">{formatDuration(g.avgMs)}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      </details>
    {/if}
  </section>

  <!-- Cột phụ: cài đặt model và effort. -->
  <div class="sticky-side">
    {#if options}
      <section class="card settings {rv}" style="--i: 1">
        <h2>Model và effort</h2>
        <div class="stack">
          <div class="field">
            <label for="model">Model</label>
            <select id="model" bind:value={model}>
              {#each options.models as m (m)}
                <option value={m}>{m}{m === options.default.model ? ' (mặc định)' : ''}</option>
              {/each}
            </select>
          </div>
          <div class="field">
            <label for="effort">Effort chung</label>
            <select id="effort" bind:value={reasoning}>
              {#each options.reasoning_levels as r (r)}
                <option value={r}>{r} · {REASONING_HINTS[r] ?? ''}{r === options.default.reasoning ? ' (mặc định)' : ''}</option>
              {/each}
            </select>
          </div>

          <details class="per-kind" open={customCount > 0}>
            <summary>Effort riêng theo loại việc{customCount ? ` (${customCount} loại)` : ''}</summary>
            <p class="muted small">Đặt effort cao hơn cho việc dài (bài đọc, đối chiếu mẫu) nếu kết quả hay sai khuôn.</p>
            <div class="kinds">
              {#each options.kinds as k (k)}
                <div class="field kind">
                  <label for="k-{k}">{kindLabel(k)}</label>
                  <select id="k-{k}" bind:value={byKind[k]}>
                    <option value="">Theo mức chung ({reasoning})</option>
                    {#each options.reasoning_levels as r (r)}
                      <option value={r}>{r}</option>
                    {/each}
                  </select>
                </div>
              {/each}
            </div>
          </details>

          <div class="actions save-row">
            <button class="btn primary save" type="button" disabled={saving} onclick={save}>
              {saving ? 'Đang lưu…' : 'Lưu cài đặt'}
            </button>
          </div>
          {#if notice}<p class="notice small">{notice}</p>{/if}
        </div>
      </section>
    {:else}
      <div class="skeleton sk-block" style="height: 280px" aria-busy="true" aria-label="Đang tải"></div>
    {/if}
  </div>
</div>

<style>
  /* Ô lưới không co hẹp hơn nội dung (bảng rộng): bảng tự cuộn ngang trong .table-wrap. */
  .stack-lg > :global(*),
  .stack > :global(*) {
    min-width: 0;
  }

  .head-row {
    margin-bottom: 14px;
  }
  .head-row h2 {
    margin: 0;
  }

  /* Viên thuốc báo tình trạng kết nối. */
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    padding: 0 14px 0 12px;
    border-radius: 999px;
    font-size: var(--fs-sm);
    font-weight: 600;
    background: var(--surface-2);
    border: 1px solid var(--line);
    color: var(--muted);
  }
  .pill .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--faint);
  }
  .pill.on {
    background: var(--theme-soft);
    border-color: transparent;
    color: var(--theme-ink);
  }
  .pill.on .dot {
    background: var(--theme);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--theme) 20%, transparent);
  }
  .pill.bad {
    background: var(--danger-soft);
    border-color: transparent;
    color: var(--danger);
  }
  .pill.bad .dot {
    background: var(--danger);
  }
  .pill-sk {
    display: inline-block;
    width: 190px;
    height: 36px;
    border-radius: 999px;
  }
  .health-note {
    margin: -8px 0 18px;
  }

  /* Bộ lọc phân đoạn: mỗi ô có số việc trên, nhãn dưới. */
  .seg {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--n), minmax(0, 1fr));
    padding: 3px;
    margin-bottom: 14px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--line) 80%, #fff);
  }
  .seg::before {
    content: '';
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: calc((100% - 6px) / var(--n));
    border-radius: 11px;
    background: var(--card);
    box-shadow: var(--shadow-sm);
    transform: translateX(calc(var(--idx) * 100%));
    transition: transform var(--dur) var(--ease-out);
  }
  .seg a {
    position: relative;
    display: grid;
    justify-items: center;
    align-content: start;
    min-height: 60px;
    padding: 8px 2px 4px;
    border-radius: 11px;
    color: var(--muted);
    text-decoration: none;
    line-height: 1.2;
  }
  .seg a strong {
    font-size: var(--fs-lg);
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }
  .seg a span {
    font-size: var(--fs-xs);
    font-weight: 600;
    text-align: center;
  }
  .more {
    display: flex;
    justify-content: center;
    margin-top: 14px;
  }
  .seg a.on span {
    color: var(--theme-ink);
  }
  .seg a.danger strong {
    color: var(--danger);
  }

  /* Danh sách việc. */
  .jobs {
    margin-top: 4px;
  }
  .job {
    display: grid;
    gap: 2px;
  }
  .meta {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.85em;
  }
  .badge.run {
    background: var(--theme-soft);
    border-color: transparent;
    color: var(--theme-ink);
  }
  .spark {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--theme);
    animation: lg-pulse 1.4s ease-in-out infinite;
  }
  @keyframes lg-pulse {
    50% {
      opacity: 0.3;
    }
  }
  .err {
    margin-top: 4px;
    color: var(--danger);
    font-size: var(--fs-sm);
    overflow-wrap: anywhere;
  }
  .err summary {
    cursor: pointer;
  }
  .err p {
    margin: 4px 0 0;
  }
  .job .btn {
    justify-self: start;
    margin-top: 8px;
  }
  .by-kind {
    margin-top: 16px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .by-kind summary {
    cursor: pointer;
    min-height: 32px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .by-kind .table-wrap {
    margin-top: 6px;
  }

  /* Cài đặt. */
  .settings h2 {
    margin: 0 0 14px;
  }
  .per-kind summary {
    cursor: pointer;
    min-height: 32px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .per-kind > p {
    margin: 6px 0 10px;
  }
  .kinds {
    display: grid;
    gap: 10px;
  }
  .field.kind {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
    align-items: center;
    gap: 10px;
  }
  .field.kind label {
    font-weight: 500;
  }
  .field.kind select {
    min-height: 44px;
  }
  .save {
    width: 100%;
  }
  @media (min-width: 768px) {
    .save {
      width: auto;
      min-width: 160px;
    }
    .save-row {
      justify-content: flex-end;
    }
  }
  .settings .notice {
    margin: 0;
  }
</style>
