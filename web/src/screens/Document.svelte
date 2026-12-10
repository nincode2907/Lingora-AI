<script>
  /**
   * Duyệt từ và mẫu rút ra từ một tài liệu. App đã đối chiếu từng từ với JMdict:
   *   - Khớp từ điển: thêm được.
   *   - Cách đọc khác từ điển: thêm theo dạng từ điển (sếp xem lại cách đọc trước khi chọn).
   *   - Không có trong từ điển: chỉ hiện, không thêm được.
   *   - Đã có trong kho (kể cả từ chưa học): chọn thì chỉ nối với tài liệu, không đổi lịch ôn.
   * Mẫu ngữ pháp chỉ thêm được khi có trong danh sách mẫu của kho.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';
  import SourceDocs from '../components/SourceDocs.svelte';

  let { id } = $props();

  let page = $state(null);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);
  let selected = $state(new Set());
  let showBody = $state(false);
  let opened = $state(new Set());
  // Ứng viên đã hiện ít nhất một lần: chỉ ứng viên mới xuất hiện mới được chọn theo mặc định,
  // lựa chọn sếp đã thao tác giữ nguyên khi danh sách cập nhật.
  const seen = new Set();

  const GROUPS = [
    { key: 'match', title: 'Khớp từ điển', note: 'Từ có trong JMdict đúng chữ viết và cách đọc.', defaultOn: true },
    {
      key: 'reading_mismatch',
      title: 'Cách đọc khác từ điển',
      note: 'Chữ viết có trong JMdict nhưng cách đọc AI đưa ra khác; nếu chọn, app thêm theo cách đọc của từ điển (từ đã có trong kho thì chỉ ghi nguồn tài liệu).',
      defaultOn: false,
    },
    { key: 'in_store', title: 'Đã có trong kho', note: 'Từ đã có trong kho (kể cả từ chưa học); chọn thì chỉ ghi nguồn tài liệu, lịch ôn giữ nguyên.', defaultOn: true },
    { key: 'grammar', title: 'Mẫu ngữ pháp', note: 'Mẫu có trong danh sách mẫu của kho.', defaultOn: true },
    { key: 'not_found', title: 'Không có trong từ điển', note: 'Không thêm được vào kho (chưa đối chiếu được với JMdict).', defaultOn: false },
    { key: 'grammar_unlisted', title: 'Mẫu ngoài danh sách', note: 'Chỉ để sếp biết; chưa thêm được vào kho.', defaultOn: false },
  ];

  const STATE_LABEL = { learning: 'đang học', mastered: 'đã thuộc', known_before: 'đã biết', dropped: 'đã bỏ' };
  const ACTION_LABEL = { created: 'thêm mới', scheduled: 'vào lịch ôn', linked: 'ghi nguồn' };

  const POLL_MS = 5000;
  let timer = null;
  let closed = false;

  function selectable(c) {
    return c.addable && !c.accepted_item_id;
  }

  async function load() {
    try {
      page = await api.document(id);
      const on = new Set(GROUPS.filter((g) => g.defaultOn).map((g) => g.key));
      const fresh = page.candidates.filter((c) => !seen.has(c.id));
      for (const c of fresh) seen.add(c.id);
      const add = fresh.filter((c) => selectable(c) && on.has(c.group)).map((c) => c.id);
      if (add.length) selected = new Set([...selected, ...add]);
    } catch (e) {
      error = e.message;
    }
    clearTimeout(timer);
    // Cập nhật tiếp khi còn đoạn chờ rút từ, hoặc mục vừa thêm còn chờ soạn nghĩa và ví dụ.
    const waiting = page && (page.progress.pending > 0 || page.enriching > 0);
    if (!closed && page?.ai_enabled && waiting) timer = setTimeout(load, POLL_MS);
  }

  onMount(() => {
    load();
    return () => {
      closed = true;
      clearTimeout(timer);
    };
  });

  function toggle(cid) {
    const next = new Set(selected);
    if (next.has(cid)) next.delete(cid);
    else next.add(cid);
    selected = next;
  }

  function toggleGroup(list, on) {
    const next = new Set(selected);
    for (const c of list) {
      if (!selectable(c)) continue;
      if (on) next.add(c.id);
      else next.delete(c.id);
    }
    selected = next;
  }

  async function accept() {
    busy = true;
    error = '';
    notice = '';
    try {
      const out = await api.acceptCandidates(id, [...selected]);
      const by = {};
      for (const a of out.accepted) by[a.action] = (by[a.action] ?? 0) + 1;
      const parts = Object.entries(by).map(([k, n]) => `${n} ${ACTION_LABEL[k] ?? k}`);
      notice = `Đã nhận ${out.accepted.length} mục (${parts.join(', ')}); ${out.new_cards} thẻ ôn mới.` +
        (out.jobs ? ` ${brand.features.coach} soạn nghĩa và ví dụ theo tài liệu ở nền.` : '');
      selected = new Set();
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  async function retry(jobId) {
    try {
      await api.retryJob(jobId);
      await load();
    } catch (e) {
      error = e.message;
    }
  }

  function toggleOpen(cid) {
    const next = new Set(opened);
    if (next.has(cid)) next.delete(cid);
    else next.add(cid);
    opened = next;
  }

  /** Từ đã có trong kho và đã có ví dụ hoặc nguồn để xem (chưa có trang riêng cho từ). */
  function hasDetails(c) {
    return c.kind !== 'grammar' && (c.accepted_item_id ?? c.item_id) && (c.examples?.length || c.documents?.length);
  }

  function link(c) {
    const target = c.accepted_item_id ?? c.item_id;
    if (!target) return null;
    return c.kind === 'grammar' ? href('grammar', target) : null;
  }

  const groups = $derived(
    page
      ? GROUPS.map((g) => ({ ...g, list: page.candidates.filter((c) => c.group === g.key) })).filter((g) => g.list.length)
      : [],
  );
</script>

{#if error}<p class="error">{error}</p>{/if}

{#if page}
  <p class="small"><a href="#/documents">← Tài liệu</a></p>
  <h1>{page.title}</h1>
  <p class="small muted">
    {page.char_count.toLocaleString('vi-VN')} ký tự · {page.progress.chunks} đoạn
    {#if page.items.length} · {page.items.length} mục đã nối với tài liệu{/if}
  </p>

  {#if page.progress.pending > 0}
    <p class="ai small" class:off={!page.ai_enabled}>
      {#if page.ai_enabled}
        {brand.features.coach} đang rút từ: xong {page.progress.done}/{page.progress.chunks} đoạn.
      {:else}
        Chưa nối codex-server: việc rút từ nằm chờ ({page.progress.pending} đoạn); tài liệu đã lưu.
      {/if}
    </p>
  {/if}
  {#if page.failed_jobs.length}
    <div class="card">
      <p class="error small">{page.failed_jobs.length} đoạn rút từ bị lỗi sau nhiều lần thử.</p>
      {#each page.failed_jobs as j (j.id)}
        <div class="small failed">
          <span class="muted">{j.error ?? 'lỗi không rõ'}</span>
          <button class="btn" type="button" onclick={() => retry(j.id)}>Thử lại</button>
        </div>
      {/each}
    </div>
  {/if}

  <button class="btn small" type="button" onclick={() => (showBody = !showBody)}>
    {showBody ? 'Ẩn nội dung' : 'Xem nội dung tài liệu'}
  </button>
  {#if showBody}
    <pre class="card ja body">{page.body}</pre>
  {/if}

  {#if notice}<p class="notice small">{notice}</p>{/if}

  {#if page.candidates.length === 0 && page.progress.pending === 0}
    <p class="muted">Không rút được từ hay mẫu nào từ tài liệu này.</p>
  {/if}

  {#each groups as g (g.key)}
    <section>
      <h2>{g.title} <span class="muted small">({g.list.length})</span></h2>
      <p class="muted small">{g.note}</p>
      {#if g.list.some(selectable)}
        <p class="small">
          <button class="linkish" type="button" onclick={() => toggleGroup(g.list, true)}>Chọn hết</button>
          ·
          <button class="linkish" type="button" onclick={() => toggleGroup(g.list, false)}>Bỏ chọn</button>
        </p>
      {/if}
      <ul class="cands">
        {#each g.list as c (c.id)}
          <li class="card" class:done={c.accepted_item_id}>
            <label class="row">
              {#if selectable(c)}
                <input type="checkbox" checked={selected.has(c.id)} onchange={() => toggle(c.id)} />
              {:else}
                <span class="box" aria-hidden="true">{c.accepted_item_id ? '✓' : ''}</span>
              {/if}
              <span class="main">
                {#if c.kind === 'grammar'}
                  <strong class="ja">{c.pattern ?? c.surface}</strong>
                  {#if c.level}<span class="badge">N{c.level}</span>{/if}
                {:else}
                  <strong class="ja">{c.dict_written ?? c.ai_written ?? c.surface}</strong>
                  <span class="ja muted">{c.dict_reading ?? c.ai_reading ?? ''}</span>
                  {#if c.level}<span class="badge">N{c.level}</span>{/if}
                  {#if c.group === 'reading_mismatch'}
                    <span class="small warn">AI đọc «<span class="ja">{c.ai_reading}</span>», từ điển «<span class="ja">{c.dict_reading}</span>»</span>
                    {#if c.item_id}<span class="small muted">đã có trong kho: chọn thì chỉ ghi nguồn</span>{/if}
                  {/if}
                {/if}
                {#if c.item_state}<span class="small muted"> · {STATE_LABEL[c.item_state] ?? c.item_state}</span>{/if}
                {#if c.accepted_item_id}<span class="small ok"> · đã thêm</span>{/if}
                {#if c.meanings.length}
                  <span class="small meaning">{c.meanings.slice(0, 3).join('; ')}</span>
                {/if}
                {#if c.context}
                  <span class="small ja ctx">{c.context}</span>
                {/if}
                {#if link(c)}<a class="small" href={link(c)}>Mở trang mẫu</a>{/if}
              </span>
            </label>
            {#if hasDetails(c)}
              <button class="linkish small" type="button" onclick={() => toggleOpen(c.id)}>
                {opened.has(c.id) ? 'Ẩn ví dụ và nguồn' : 'Xem ví dụ và nguồn'}
              </button>
              {#if opened.has(c.id)}
                <div class="details">
                  <SourceDocs documents={c.documents ?? []} />
                  {#each c.examples ?? [] as ex (ex.id)}
                    <div class="example">
                      <div class="ja">{ex.text}</div>
                      {#if ex.reading}<div class="ja muted small">{ex.reading}</div>{/if}
                      {#if ex.translation_vi}<div class="small">{ex.translation_vi}</div>{/if}
                    </div>
                  {:else}
                    <p class="muted small">Chưa có câu ví dụ; {brand.features.coach} soạn ở nền.</p>
                  {/each}
                </div>
              {/if}
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/each}

  {#if page.candidates.some(selectable)}
    <div class="bar">
      <button class="btn primary block" type="button" disabled={busy || selected.size === 0} onclick={accept}>
        {busy ? 'Đang thêm…' : `Thêm ${selected.size} mục đã chọn`}
      </button>
      <p class="small muted">Mục thêm từ tài liệu không tính vào giới hạn từ mới mỗi ngày.</p>
    </div>
  {/if}
{:else if !error}
  <p class="muted">Đang tải…</p>
{/if}

<style>
  .failed {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
    margin-top: 4px;
  }
  .body {
    white-space: pre-wrap;
    max-height: 50vh;
    overflow: auto;
    font-size: 1rem;
  }
  .cands {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .cands li.done {
    opacity: 0.75;
  }
  .row {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    cursor: pointer;
  }
  .row input {
    width: 22px;
    height: 22px;
    margin-top: 2px;
    flex: none;
  }
  .box {
    width: 22px;
    flex: none;
    text-align: center;
    color: var(--theme);
  }
  .main {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 8px;
    align-items: baseline;
  }
  .meaning,
  .ctx {
    flex-basis: 100%;
  }
  .ctx {
    color: var(--muted);
  }
  .warn {
    color: var(--danger);
  }
  .ok {
    color: var(--theme);
  }
  .notice {
    color: var(--theme);
  }
  .linkish {
    border: 0;
    background: none;
    padding: 0;
    color: var(--theme);
    font: inherit;
    cursor: pointer;
    text-decoration: underline;
  }
  .bar {
    position: sticky;
    /* Trên điện thoại đứng ngay trên thanh tab ở đáy. */
    bottom: var(--tabbar-space, 0px);
    padding: 8px 0;
    background: var(--bg, #f0faf9);
  }
  .ai.off {
    color: var(--muted);
  }
  .details {
    margin: 6px 0 0 32px;
  }
  .example {
    margin-top: 6px;
  }
</style>
