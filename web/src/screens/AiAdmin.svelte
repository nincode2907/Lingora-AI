<script>
  /**
   * Quản trị AI (#/ai-admin, Coach đợt 6): phần kỹ thuật tách khỏi màn Lingora Coach của người học.
   *   Kết nối codex-server, việc đang chuẩn bị, soạn hàng loạt cho Ngữ pháp, việc cần thử lại, việc
   *   đã xong, hàng đợi lọc theo trạng thái, thống kê theo loại việc (soạn lại, thử lại, thời gian
   *   trung vị; máy chủ tính từ bảng ai_job), mô hình AI và mức suy luận, cấu hình máy chủ.
   * Không lệnh nào ở đây gọi AI: “Kiểm tra lại kết nối” chỉ hỏi /health, “Thử lại” chỉ đặt việc về chờ.
   */
  import { backTo } from '../back-nav.js';
  import { onMount } from 'svelte';

  // Nhật ký vòng đời bài giảng ngữ pháp của tab này (lesson-trace.js), để tra khi bài AI soạn xong mà không hiện.
  let traceList = $state([]);
  const traceGaps = $derived(findGaps(traceList));
  const traceTail = $derived(traceList.slice(-20).reverse());
  const traceTime = (at) => new Date(at).toLocaleTimeString('vi-VN');
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import GrammarBatch from '../components/GrammarBatch.svelte';
  import { readTrace, clearTrace, findGaps } from '../lesson-trace.js';
  import {
    REASONING_HINTS,
    STATUS_LABELS,
    canRetry,
    formatDuration,
    kindLabel,
    modelLine,
    overridesByKind,
    modelsByKind,
    settingsPayload,
    statusLabel,
    summarizeJob,
    plainReason,
    isPreparing,
    preparingSummary,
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
  // jobs: mọi việc gần nhất (cho phần lời thường); listed: danh sách đã lọc theo trạng thái.
  const cachedAll = peek(jobsPath(''));
  let jobs = $state(cachedAll ?? cachedJobs ?? null);
  let listed = $state(cachedJobs ?? null);
  let stats = $state(peek('/ai/stats')?.kinds ?? null);
  let checking = $state(false);
  let checkedAt = $state(0);
  let options = $state(null);
  let model = $state('');
  let reasoning = $state('');
  let byKind = $state({});
  // Model riêng theo loại việc ('' = theo model chung).
  let modelByKind = $state({});
  let error = $state('');
  let queueError = $state('');
  let notice = $state('');
  let saving = $state(false);
  let retrying = $state(0);
  // Danh sách dài thì chỉ hiện một phần đầu, bấm để hiện thêm.
  const PAGE = 8;
  let shown = $state(PAGE);

  /** Bộ lọc: mã trạng thái rỗng là “Tất cả”. */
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
      const [h, all, part, st] = await Promise.all([
        api.aiHealth(),
        api.aiJobs(''),
        status ? api.aiJobs(status) : Promise.resolve(null),
        api.aiStats().catch(() => null),
      ]);
      if (seq !== loadSeq) return;
      health = h;
      jobs = all;
      listed = part ?? all;
      if (st) stats = st.kinds;
      queueError = '';
    } catch (e) {
      if (seq !== loadSeq) return;
      queueError = e.message;
    }
  }

  // Bấm “Kiểm tra lại kết nối”: chỉ hỏi /health (codex-server báo còn sống hay không), không gọi model.
  async function recheck() {
    checking = true;
    queueError = '';
    try {
      const [h] = await Promise.all([api.aiHealth(), new Promise((r) => setTimeout(r, 500))]);
      health = h;
      checkedAt = Date.now();
    } catch (e) {
      queueError = e.message;
    } finally {
      checking = false;
    }
  }

  function applySettings(view) {
    options = view;
    model = view.settings.model;
    reasoning = view.settings.reasoning;
    const loaded = overridesByKind(view.settings);
    const loadedModels = modelsByKind(view.settings);
    const all = {};
    const allModels = {};
    for (const k of view.kinds) {
      all[k] = loaded[k] ?? '';
      allModels[k] = loadedModels[k] ?? '';
    }
    byKind = all;
    modelByKind = allModels;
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
      applySettings(await api.saveAiSettings(settingsPayload(model, reasoning, byKind, modelByKind)));
      notice = 'Đã lưu. Việc chạy sau dùng cài đặt mới; việc đã xong giữ nguyên (bấm “Soạn lại” ở từng mục nếu muốn soạn lại).';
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

  const preparing = $derived((jobs?.recent ?? []).filter(isPreparing));
  const needRetry = $derived((jobs?.recent ?? []).filter(canRetry));
  const doneJobs = $derived((jobs?.recent ?? []).filter((j) => j.status === 'done'));
  const prep = $derived(preparingSummary(jobs));
  // Gom việc đang chuẩn bị theo loại: “Soạn nghĩa… · 3 việc”.
  const preparingGroups = $derived(groupPlain(preparing));
  function groupPlain(list) {
    const m = new Map();
    for (const j of list) {
      const t = summarizeJob(j);
      const g = m.get(t) ?? { title: t, n: 0, running: 0 };
      g.n += 1;
      if (j.status === 'running') g.running += 1;
      m.set(t, g);
    }
    return [...m.values()];
  }
  let doneShown = $state(5);
  const customCount = $derived(Object.keys(byKind).filter((k) => byKind[k] || modelByKind[k]).length);
  const filterIndex = $derived(Math.max(0, filters.findIndex(([code]) => code === status)));
  const countOf = (code) => (jobs ? (code ? jobs.counts[code] : Object.values(jobs.counts).reduce((a, b) => a + b, 0)) : 0);
  // Màu huy hiệu theo trạng thái việc.
  const badgeOf = (st) => (st === 'done' ? 'ok' : st === 'failed' ? 'bad' : st === 'running' ? 'run' : '');
</script>

<a class="back" href="#/ai" onclick={(e) => backTo('#/ai', e)}>
  <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
  {brand.features.coach}
</a>

<div class="page-head">
  <div>
    <h1>Quản trị AI</h1>
    <p>Kết nối, hàng đợi việc nền, mô hình AI và thống kê theo loại việc. Phần học của sếp nằm ở màn {brand.features.coach}.</p>
  </div>
  {#if prep.retry}<span class="badge warn">{prep.retry} việc cần thử lại</span>{/if}
</div>

{#if error}<p class="error">{error}</p>{/if}
{#if queueError}<p class="error">{queueError}</p>{/if}

<div class="tech-body">
  <!-- Kết nối: một câu nói rõ tình trạng, một nút kiểm tra lại (chỉ ping codex-server, không gọi model). -->
  <section class="card conn" aria-live="polite" aria-label="Kết nối">
    <div class="conn-main">
      {#if !health}
        <span class="skeleton pill-sk" aria-label="Đang kiểm tra kết nối"></span>
      {:else if !health.configured}
        <span class="pill off"><span class="dot"></span>{brand.features.coach} chưa kết nối</span>
      {:else if health.ok}
        <span class="pill on"><span class="dot"></span>{brand.features.coach} đã kết nối</span>
      {:else}
        <span class="pill bad"><span class="dot"></span>{brand.features.coach} không phản hồi</span>
      {/if}
      {#if health}
        <p class="conn-text">
          {#if !health.configured}
            Máy chủ chưa được nối với dịch vụ AI. Các việc soạn nội dung vẫn được xếp hàng và chờ sẵn; ôn tập, học từ đã có vẫn dùng bình thường.
          {:else if health.ok}
            Sẵn sàng làm việc ngầm.
            {#if (health.active_requests ?? 0) + (health.queued_requests ?? 0) > 0}
              Dịch vụ AI đang bận với {health.active_requests ?? 0} yêu cầu và {health.queued_requests ?? 0} đang chờ (dùng chung với các app khác).
            {/if}
          {:else}
            Dịch vụ AI hiện không trả lời. Việc soạn nội dung được giữ lại và tự thử lại sau khoảng 15 phút.
          {/if}
        </p>
      {/if}
    </div>
    <div class="conn-act">
      <button class="btn" type="button" disabled={checking} onclick={recheck}>
        {#if checking}<span class="spin" aria-hidden="true"></span>Đang kiểm tra…{:else}Kiểm tra lại kết nối{/if}
      </button>
      {#if checkedAt && !checking}<span class="faint small" role="status">Vừa kiểm tra xong</span>{/if}
    </div>
  </section>

  <div class="layout-main-side main-grid">
    <div class="stack-lg">
      <section class="panel {rv}" aria-labelledby="c-prep">
        <div class="row between head-row">
          <h3 id="c-prep">Coach đang chuẩn bị{#if jobs}{' · '}{prep.preparing} việc{/if}</h3>
        </div>
        {#if !jobs}
          <div class="stack" aria-busy="true" aria-label="Đang tải">
            {#each [0, 1] as n (n)}
              <div class="skeleton" style="height: 52px; border-radius: 12px"></div>
            {/each}
          </div>
        {:else if preparingGroups.length}
          {#if health && !health.ok}
            <p class="muted small lead">Các việc này đang chờ {brand.features.coach} kết nối; có kết nối là chạy ngay, không cần làm gì thêm.</p>
          {/if}
          <ul class="list plain">
            {#each preparingGroups as g (g.title)}
              <li>
                <span class="what">{g.title}</span>
                <span class="badge" class:run={g.running > 0}>{#if g.running}<span class="spark"></span>{/if}{g.n} việc{g.running ? `, ${g.running} đang chạy` : ' đang chờ'}</span>
              </li>
            {/each}
          </ul>
          {#if prep.others > 0}
            <p class="muted small more-note">Còn {prep.others} việc khác trong hàng đợi.</p>
          {/if}
        {:else}
          <p class="muted">Hiện không có việc nào đang chờ. Khi sếp tạo bài, thêm tài liệu hay vào một chữ mới, các việc soạn sẽ hiện ở đây.</p>
        {/if}
      </section>

      <GrammarBatch />

      {#if needRetry.length}
        <section class="panel retry-card {rv}" aria-labelledby="c-retry">
          <div class="row between head-row">
            <h3 id="c-retry">Cần thử lại</h3>
            <span class="badge warn">{needRetry.length} việc</span>
          </div>
          <ul class="list plain">
            {#each needRetry as j (j.id)}
              <li class="retry-item">
                <div class="rt">
                  <span class="what">{summarizeJob(j)} <span class="badge warn">{statusLabel(j).toLowerCase()}</span></span>
                  <span class="muted small">{plainReason(j)}{#if j.attempts > 1}{' '}Đã thử {j.attempts} lần.{/if}</span>
                </div>
                <button class="btn soft sm" type="button" disabled={retrying === j.id} onclick={() => retry(j.id)}>
                  {retrying === j.id ? 'Đang đặt lại…' : 'Thử lại'}
                </button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}

      <section class="panel {rv}" aria-labelledby="c-done">
        <div class="row between head-row">
          <h3 id="c-done">Đã soạn xong</h3>
          {#if jobs}<span class="muted small">{jobs.counts.done} việc</span>{/if}
        </div>
        {#if !jobs}
          <div class="skeleton" style="height: 52px; border-radius: 12px" aria-busy="true"></div>
        {:else if doneJobs.length}
          <ul class="list plain">
            {#each doneJobs.slice(0, doneShown) as j (j.id)}
              <li>
                <span class="what">{summarizeJob(j)}</span>
                <span class="faint small when">{when(j.finished_at ?? j.updated_at)}</span>
              </li>
            {/each}
          </ul>
          {#if doneJobs.length > doneShown}
            <div class="more">
              <button class="btn soft sm" type="button" onclick={() => (doneShown += 5)}>Hiện thêm</button>
            </div>
          {/if}
        {:else}
          <p class="muted">Chưa có việc nào xong.</p>
        {/if}
      </section>
    </div>

    <!-- Cột phụ: Coach làm gì cho sếp. -->
    <aside class="panel about {rv}" aria-labelledby="c-about">
      <h3 id="c-about">Coach làm gì cho sếp</h3>
      <ul class="what-list">
        <li><strong>Nhận định và đề xuất</strong><span>Nhìn lại buổi học và tuần học, chỉ nói khi có số liệu làm căn cứ; đổi kế hoạch lớn phải chờ sếp duyệt.</span></li>
        <li><strong>Từ vựng</strong><span>Nghĩa tiếng Việt, âm Hán Việt, câu ví dụ.</span></li>
        <li><strong>Kanji</strong><span>Nghĩa và mẹo nhớ (đánh dấu rõ “AI”, sếp sửa được).</span></li>
        <li><strong>Ngữ pháp</strong><span>Giải thích, bài tập, so sánh các mẫu dễ nhầm.</span></li>
        <li><strong>Tài liệu và đọc hiểu</strong><span>Rút từ, mẫu từ tài liệu của sếp; viết bài đọc.</span></li>
      </ul>
      <p class="muted small">
        Mọi thứ Coach viết đều được dán nhãn “AI” và bản sếp tự sửa luôn được giữ. Coach chạy ở nền, không có nút gọi AI mỗi lần bấm.
      </p>
    </aside>
  </div>

  <section class="card kind-stats {rv}" aria-labelledby="t-stats">
    <div class="row between head-row">
      <h3 id="t-stats">Theo loại việc</h3>
      <span class="muted small">toàn bộ hàng đợi</span>
    </div>
    <p class="muted small lead">
      Soạn lại: số lần sếp bấm “Soạn lại” một việc đã xong. Thử lại: lần gọi thêm vì lỗi (tự thử lại hoặc bấm “Thử lại”).
      Trung vị: thời gian xử lý của lần gọi cuối, chỉ tính việc đã xong.
    </p>
    {#if stats === null}
      <div class="skeleton" style="height: 120px; border-radius: 12px" aria-busy="true" aria-label="Đang tải"></div>
    {:else if stats.length === 0}
      <p class="muted">Chưa có việc nào.</p>
    {:else}
      <div class="table-wrap">
        <table>
          <thead>
            <tr>
              <th>Loại việc</th>
              <th class="num">Xong</th>
              <th class="num">Lỗi</th>
              <th class="num">Soạn lại</th>
              <th class="num">Thử lại</th>
              <th class="num">Trung vị</th>
            </tr>
          </thead>
          <tbody>
            {#each stats as g (g.kind)}
              <tr>
                <td>{kindLabel(g.kind)}{#if g.open}<span class="faint small"> · {g.open} chờ</span>{/if}</td>
                <td class="num">{g.done}/{g.total}</td>
                <td class="num" class:bad={g.failed > 0}>{g.failed}</td>
                <td class="num">{g.regenerations}</td>
                <td class="num">{g.retries}</td>
                <td class="num">{formatDuration(g.median_ms)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
    {/if}
  </section>

  <div class="card tech-grid">
    <section aria-labelledby="t-queue">
      <div class="row between head-row">
        <h3 id="t-queue">Hàng đợi việc</h3>
        {#if listed}<span class="muted small">{listed.recent.length} việc đang hiện</span>{/if}
      </div>

      <div class="seg" role="tablist" aria-label="Lọc theo trạng thái" style="--n: {filters.length}; --w: {1 / filters.length}; --idx: {filterIndex}">
        {#each filters as [code, label] (code)}
          <a
            role="tab"
            aria-selected={code === status}
            class:on={code === status}
            class:danger={code === 'failed' && jobs && jobs.counts.failed > 0}
            href={code ? `#/ai-admin/${code}` : '#/ai-admin'}
          >
            <strong>{jobs ? countOf(code) : '–'}</strong>
            <span>{label}</span>
          </a>
        {/each}
      </div>

      {#if !listed}
        <div class="stack" aria-busy="true" aria-label="Đang tải">
          {#each [0, 1, 2] as n (n)}
            <div class="skeleton" style="height: 64px; border-radius: 12px"></div>
          {/each}
        </div>
      {:else if listed.recent.length === 0}
        <p class="muted">Không có việc nào{status ? ` ở trạng thái “${STATUS_LABELS[status]}”` : ''}.</p>
      {:else}
        <ul class="list jobs">
          {#each listed.recent.slice(0, shown) as j (j.id)}
            <li class="job">
              <div class="row between">
                <strong>{kindLabel(j.kind)}</strong>
                <span class="badge {badgeOf(j.status)}">{#if j.status === 'running'}<span class="spark"></span>{/if}{statusLabel(j)}</span>
              </div>
              <p class="muted small meta">
                #{j.id} · <span class="mono">{j.input_key}</span> · {when(j.updated_at)}
                {#if j.attempts > 1}· thử {j.attempts} lần{/if}
              </p>
              {#if modelLine(j) || j.duration_ms !== null}
                <p class="small meta">
                  {#if modelLine(j)}<span class="mono">{modelLine(j)}</span>{:else}<span class="muted">chưa ghi mô hình AI</span>{/if}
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
        {#if listed.recent.length > shown}
          <div class="more">
            <button class="btn soft sm" type="button" onclick={() => (shown += PAGE)}>Hiện thêm {Math.min(PAGE, listed.recent.length - shown)} việc</button>
          </div>
        {/if}
      {/if}
    </section>

    <div class="tech-side">
      {#if options}
        <section class="settings" aria-labelledby="t-set">
          <h3 id="t-set">Mô hình AI và mức suy luận</h3>
          <div class="stack">
            <div class="field">
              <label for="model">Mô hình AI</label>
              <select id="model" bind:value={model}>
                {#each options.models as m (m)}
                  <option value={m}>{m}{m === options.default.model ? ' (mặc định)' : ''}</option>
                {/each}
              </select>
            </div>
            <div class="field">
              <label for="effort">Mức suy luận chung</label>
              <select id="effort" bind:value={reasoning}>
                {#each options.reasoning_levels as r (r)}
                  <option value={r}>{r} · {REASONING_HINTS[r] ?? ''}{r === options.default.reasoning ? ' (mặc định)' : ''}</option>
                {/each}
              </select>
            </div>

            <details class="per-kind" open={customCount > 0}>
              <summary>Model và mức suy luận riêng theo loại việc{customCount ? ` (${customCount} loại)` : ''}</summary>
              <p class="muted small">
                Đặt mức cao hơn cho việc dài (bài đọc, đối chiếu mẫu) nếu kết quả hay sai khuôn. Việc của Coach có sẵn mức riêng:
                lời hằng ngày dùng model nhẹ, nhóm Unit và tư vấn nhịp cần suy luận hơn, chat dùng model mạnh hơn.
              </p>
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
                    <select aria-label="Model cho {kindLabel(k)}" bind:value={modelByKind[k]}>
                      <option value="">Theo model chung ({model})</option>
                      {#each options.models as m (m)}
                        <option value={m}>{m}</option>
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
        <div class="skeleton" style="height: 220px; border-radius: 12px" aria-busy="true" aria-label="Đang tải"></div>
      {/if}

      <section class="server" aria-labelledby="t-srv">
        <h3 id="t-srv">Cấu hình máy chủ</h3>
        {#if health}
          <dl class="kv">
            <dt>Địa chỉ codex-server</dt>
            <dd>{health.configured ? 'đã đặt' : 'chưa đặt'} (biến <code>CODEX_SERVER_URL</code>)</dd>
            <dt>Trạng thái</dt>
            <dd>{!health.configured ? 'chưa kết nối' : health.ok ? 'đang chạy' : 'không trả lời'}</dd>
            {#if health.configured && health.ok}
              <dt>Yêu cầu đang xử lý / chờ</dt>
              <dd>{health.active_requests ?? 0} / {health.queued_requests ?? 0}</dd>
            {/if}
            {#if health.configured && !health.ok && health.error}
              <dt>Lỗi</dt>
              <dd class="mono">{health.error}</dd>
            {/if}
          </dl>
          {#if !health.configured}
            <p class="muted small">Đặt <code>CODEX_SERVER_URL</code> ở máy chủ thật rồi khởi động lại; bản xem thử không có kết nối này.</p>
          {/if}
        {:else}
          <div class="skeleton" style="height: 60px; border-radius: 12px" aria-busy="true"></div>
        {/if}
      </section>

      <details class="trace" ontoggle={(e) => e.currentTarget.open && (traceList = readTrace())}>
        <summary>Nhật ký cập nhật bài giảng (tab này)</summary>
        <p class="muted small">
          Ghi lúc trang ngữ pháp nhận tin AI xong, tải lại, nhận bản nào và hiện bản nào. Máy chủ ghi phần của mình vào log
          với nhãn <code>lesson_trace</code>.
        </p>
        {#if traceGaps.length}
          <p class="small warn">
            Có {traceGaps.length} lần đã nhận bài mới mà màn chưa hiện (mẫu {traceGaps.map((g) => g.item).join(', ')}).
          </p>
        {/if}
        {#if traceTail.length}
          <ol class="trace-list mono small">
            {#each traceTail as e, i (i)}
              <li>
                {traceTime(e.at)} · {e.step} · mẫu {e.item ?? '—'}{e.seq ? ` · #${e.seq}` : ''}{e.reason ? ` · ${e.reason}` : ''}{e.stale ? ' · bỏ (đến muộn)' : ''}{e.job ? ` · việc ${e.job}` : ''}{e.step === 'render' ? ` · tab ${e.mode}/${e.tab}` : ''}{e.revision !== undefined ? ` · bản ${e.revision ?? 'không có'}` : ''}
              </li>
            {/each}
          </ol>
          <button class="btn sm" type="button" onclick={() => (clearTrace(), (traceList = []))}>Xoá nhật ký</button>
        {:else}
          <p class="muted small">Chưa có dòng nào.</p>
        {/if}
      </details>
    </div>
  </div>
</div>

<style>
  /* ---- Kỹ thuật ---- */
  .panel h3 {
    margin: 0 0 12px;
  }
  .head-row h3 {
    margin: 0;
  }
  .conn {
    margin-bottom: 0;
  }

  /* Ô lưới không co hẹp hơn nội dung (bảng rộng): bảng tự cuộn ngang trong .table-wrap. */
  .stack-lg > :global(*),
  .stack > :global(*) {
    min-width: 0;
  }

  .head-row {
    margin-bottom: 14px;
  }

  /* Kết nối: viên thuốc + câu giải thích bên trái, nút kiểm tra bên phải. */
  .conn {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 14px 20px;
  }
  .conn-main {
    flex: 1 1 320px;
    min-width: 0;
    display: grid;
    justify-items: start;
    gap: 8px;
  }
  .conn-text {
    margin: 0;
    max-width: 64ch;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .conn-act {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
  }
  .spin {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--theme) 25%, transparent);
    border-top-color: var(--theme);
    animation: lg-spin 0.8s linear infinite;
  }
  @keyframes lg-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (max-width: 479.98px) {
    .conn-act .btn {
      width: 100%;
    }
  }

  /* Phần lời thường: mỗi hàng một việc, chữ thường to rõ */
  .plain > li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 12px;
  }
  .what {
    flex: 1 1 200px;
    min-width: 0;
    font-weight: 600;
  }
  .when {
    white-space: nowrap;
  }
  .lead {
    margin: 0 0 10px;
  }
  .more-note {
    margin: 10px 0 0;
  }
  .retry-card {
    border-color: color-mix(in srgb, var(--warn) 30%, var(--line));
  }
  .retry-item .rt {
    flex: 1 1 220px;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .about h3 {
    margin: 0 0 12px;
  }
  .what-list {
    list-style: none;
    margin: 0 0 12px;
    padding: 0;
    display: grid;
    gap: 12px;
  }
  .what-list li {
    display: grid;
    gap: 1px;
  }
  .what-list span {
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  /* Thân trang. */
  .tech-body {
    display: grid;
    gap: 22px;
  }
  /* Bảng “Theo loại việc” rộng hơn màn điện thoại: cuộn trong .table-wrap, không kéo cả trang. */
  .tech-body > * {
    min-width: 0;
  }
  .tech-grid {
    display: grid;
    gap: 28px;
  }
  .tech-side {
    display: grid;
    gap: 24px;
    align-content: start;
  }
  @media (min-width: 1024px) {
    .tech-grid {
      grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr);
      gap: 36px;
    }
  }
  .kv {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 14px;
    margin: 0 0 8px;
    font-size: var(--fs-sm);
  }
  .kv dt {
    color: var(--muted);
  }
  .kv dd {
    margin: 0;
    overflow-wrap: anywhere;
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
    width: calc((100% - 6px) * var(--w));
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

  /* Cài đặt. */
  .settings h3,
  .trace {
    margin-top: 16px;
  }
  .trace summary {
    cursor: pointer;
    font-weight: 600;
  }
  .trace-list {
    margin: 8px 0;
    padding-left: 18px;
    display: grid;
    gap: 4px;
    overflow-wrap: anywhere;
  }
  .warn {
    color: var(--danger, #b3261e);
  }
  .server h3,
  section h3 {
    margin: 0 0 12px;
    font-size: var(--fs-md);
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
  /* Hàng hai của mỗi loại việc: ô chọn model, thẳng cột với ô mức suy luận. */
  .field.kind select + select {
    grid-column: 2;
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

  /* ---- Màn Quản trị AI ---- */
  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 44px;
    margin: -8px 0 4px -6px;
    padding: 0 10px 0 4px;
    border-radius: 10px;
    color: var(--muted);
    font-weight: 600;
    text-decoration: none;
  }
  @media (hover: hover) {
    .back:hover {
      color: var(--theme);
    }
  }
  .page-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px 16px;
  }
  .kind-stats .lead {
    max-width: 72ch;
  }
  td.bad {
    color: var(--danger);
    font-weight: 700;
  }
</style>
