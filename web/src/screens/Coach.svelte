<script>
  /**
   * Lingora Coach (#/ai): trạng thái kết nối codex-server (chỉ hỏi /health, không gọi AI), số việc
   * theo trạng thái, các việc gần nhất kèm model, effort, thời gian gọi, lỗi và nút «Thử lại», và cài
   * đặt model/effort (model và effort chung, effort riêng theo loại việc). Đổi cài đặt chỉ áp dụng cho việc chạy sau;
   * việc đã xong giữ nguyên.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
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

  let health = $state(null);
  let jobs = $state(null);
  let options = $state(null);
  let model = $state('');
  let reasoning = $state('');
  let byKind = $state({});
  let error = $state('');
  let queueError = $state('');
  let notice = $state('');
  let saving = $state(false);
  let retrying = $state(0);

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

  // Đổi bộ lọc chỉ tải lại danh sách việc; màn hình giữ nguyên nên bản nháp cài đặt chưa lưu không mất.
  $effect(() => {
    status;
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
</script>

<h1>{brand.features.coach}</h1>
<p class="muted small">AI chạy ở nền qua codex-server; ôn và học nội dung đã lưu không phụ thuộc vào đây.</p>

{#if error}<p class="error">{error}</p>{/if}
{#if queueError}<p class="error">{queueError}</p>{/if}

<!-- Laptop: kết nối, hàng đợi và cài đặt bên trái; danh sách việc bên phải. -->
<div class="split">
  <div>
    <section class="card">
      <h2>Kết nối</h2>
      {#if !health}
        <p class="muted">Đang kiểm…</p>
      {:else if !health.configured}
        <p><span class="dot off"></span> Chưa nối codex-server</p>
        <p class="muted small">
          Chưa đặt <code>CODEX_SERVER_URL</code>: việc AI chỉ xếp hàng, chạy khi nối.
        </p>
      {:else if health.ok}
        <p><span class="dot on"></span> codex-server đang chạy</p>
        <p class="muted small">
          Đang xử lý {health.active_requests ?? 0} · đang chờ {health.queued_requests ?? 0} (của mọi app dùng chung).
        </p>
      {:else}
        <p><span class="dot bad"></span> {health.error ?? 'codex-server không trả lời'}</p>
        <p class="muted small">Việc AI giữ trong hàng đợi và tự thử lại sau 15 phút.</p>
      {/if}
    </section>

    <section class="card">
      <h2>Hàng đợi</h2>
      {#if jobs}
        <div class="counts">
          {#each ['pending', 'running', 'done', 'failed'] as s (s)}
            <a class="count" class:danger={s === 'failed' && jobs.counts.failed > 0} href={s === status ? '#/ai' : `#/ai/${s}`}
              class:active={s === status}>
              <strong>{jobs.counts[s]}</strong>
              <span>{STATUS_LABELS[s]}</span>
            </a>
          {/each}
        </div>
        {#if jobs.recent.length}
          <details class="by-kind">
            <summary>Theo loại việc ({jobs.recent.length} việc đang hiện)</summary>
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
      {:else}
        <p class="muted">Đang tải…</p>
      {/if}
    </section>

    <h2>Model và effort</h2>
    {#if options}
      <section class="card settings">
        <label>
          <span>Model</span>
          <select bind:value={model}>
            {#each options.models as m (m)}
              <option value={m}>{m}{m === options.default.model ? ' (mặc định)' : ''}</option>
            {/each}
          </select>
        </label>
        <label>
          <span>Effort chung</span>
          <select bind:value={reasoning}>
            {#each options.reasoning_levels as r (r)}
              <option value={r}>{r} · {REASONING_HINTS[r] ?? ''}{r === options.default.reasoning ? ' (mặc định)' : ''}</option>
            {/each}
          </select>
        </label>

        <details class="per-kind" open={customCount > 0}>
          <summary>Effort riêng theo loại việc{customCount ? ` (${customCount} loại)` : ''}</summary>
          <p class="muted small">Đặt effort cao hơn cho việc dài (bài đọc, đối chiếu mẫu) nếu kết quả hay sai khuôn.</p>
          {#each options.kinds as k (k)}
            <label class="kind">
              <span>{kindLabel(k)}</span>
              <select bind:value={byKind[k]}>
                <option value="">Theo mức chung ({reasoning})</option>
                {#each options.reasoning_levels as r (r)}
                  <option value={r}>{r}</option>
                {/each}
              </select>
            </label>
          {/each}
        </details>

        <button class="btn primary block" type="button" disabled={saving} onclick={save}>
          {saving ? 'Đang lưu…' : 'Lưu cài đặt'}
        </button>
        {#if notice}<p class="notice small">{notice}</p>{/if}
      </section>
    {:else}
      <p class="muted">Đang tải…</p>
    {/if}
  </div>

  <div>
    <h2>Việc gần nhất</h2>
    <div class="filters" role="tablist" aria-label="Lọc theo trạng thái">
      {#each filters as [code, label] (code)}
        <a role="tab" aria-selected={code === status} class:active={code === status} href={code ? `#/ai/${code}` : '#/ai'}>{label}</a>
      {/each}
    </div>

    {#if jobs}
      {#if jobs.recent.length === 0}
        <p class="muted">Không có việc nào{status ? ` ở trạng thái «${STATUS_LABELS[status]}»` : ''}.</p>
      {:else}
        <ul class="jobs">
          {#each jobs.recent as j (j.id)}
            <li class="card job">
              <div class="row">
                <strong>{kindLabel(j.kind)}</strong>
                <span class="badge st-{j.status}">{statusLabel(j)}</span>
              </div>
              <p class="muted small meta">
                <span class="mono">{j.input_key}</span> · {when(j.updated_at)}
                {#if j.attempts > 1}· thử {j.attempts} lần{/if}
              </p>
              <p class="small meta">
                {#if modelLine(j)}<span class="mono">{modelLine(j)}</span>{:else}<span class="muted">chưa ghi model</span>{/if}
                · {formatDuration(j.duration_ms)}
              </p>
              {#if j.error}
                <details class="err">
                  <summary>{j.error.length > 90 ? `${j.error.slice(0, 90)}…` : j.error}</summary>
                  <p class="small">{j.error}</p>
                </details>
              {/if}
              {#if canRetry(j)}
                <button class="btn" type="button" disabled={retrying === j.id} onclick={() => retry(j.id)}>
                  {retrying === j.id ? 'Đang đặt lại…' : 'Thử lại'}
                </button>
              {/if}
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>
</div>

<style>
  section.card {
    margin-bottom: 12px;
  }
  section.card h2 {
    margin-top: 0;
  }
  @media (min-width: 1024px) {
    .split > div > h2:first-child {
      margin-top: 0;
    }
  }
  .dot {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    margin-right: 6px;
    vertical-align: middle;
  }
  .dot.on {
    background: var(--theme);
  }
  .dot.off {
    background: var(--muted);
  }
  .dot.bad {
    background: var(--danger);
  }
  .counts {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 8px;
  }
  .count {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 8px 4px;
    border: 1px solid var(--line);
    border-radius: 10px;
    color: var(--text);
    text-decoration: none;
    min-height: 48px;
  }
  .count strong {
    font-size: 1.3rem;
  }
  .count span {
    font-size: 0.8rem;
    color: var(--muted);
  }
  .count.active {
    border-color: var(--theme);
    background: var(--bg);
  }
  .count.danger strong {
    color: var(--danger);
  }
  .by-kind {
    margin-top: 10px;
    font-size: 0.9rem;
  }
  .by-kind summary {
    cursor: pointer;
    padding: 8px 0;
    color: var(--muted);
  }
  .filters {
    display: flex;
    gap: 6px;
    overflow-x: auto;
    margin-bottom: 10px;
  }
  .filters a {
    flex: none;
    padding: 8px 12px;
    border-radius: 999px;
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--text);
    text-decoration: none;
    font-size: 0.9rem;
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    transition:
      border-color var(--dur-fast),
      background-color var(--dur-fast);
  }
  @media (hover: hover) {
    .filters a:not(.active):hover {
      border-color: var(--theme);
    }
  }
  .filters a.active {
    background: var(--theme);
    border-color: var(--theme);
    color: #fff;
  }
  .jobs {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .job {
    padding: 12px;
  }
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 8px;
  }
  .meta {
    margin: 4px 0 0;
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.85em;
  }
  .st-done {
    color: var(--theme);
  }
  .st-failed {
    color: var(--danger);
    border-color: var(--danger);
  }
  .st-running {
    color: var(--text);
  }
  .err {
    margin-top: 6px;
    color: var(--danger);
    font-size: 0.85rem;
    overflow-wrap: anywhere;
  }
  .err summary {
    cursor: pointer;
  }
  .job .btn {
    margin-top: 8px;
    min-height: 44px;
  }
  .settings label {
    display: grid;
    gap: 4px;
    margin-bottom: 12px;
  }
  .settings label > span {
    font-weight: 600;
    font-size: 0.9rem;
  }
  .settings select {
    min-height: 44px;
    padding: 0 10px;
    border-radius: 10px;
    border: 1px solid var(--line);
    background: var(--card);
    color: var(--text);
    font: inherit;
    width: 100%;
  }
  .per-kind {
    margin: 4px 0 14px;
  }
  .per-kind summary {
    cursor: pointer;
    font-weight: 600;
    padding: 10px 0;
  }
  .settings label.kind {
    grid-template-columns: 1fr 1fr;
    align-items: center;
    margin-bottom: 8px;
  }
  .settings label.kind > span {
    font-weight: 500;
  }
  .notice {
    color: var(--theme);
    margin-bottom: 0;
  }
</style>
