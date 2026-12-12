<script>
  /**
   * Duyệt từ và mẫu rút ra từ một tài liệu. App đã đối chiếu từng từ với JMdict:
   *   - Khớp từ điển: thêm được.
   *   - Cách đọc khác từ điển: thêm theo dạng từ điển (bạn xem lại cách đọc trước khi chọn).
   *   - Không có trong từ điển: chỉ hiện, không thêm được.
   *   - Đã có trong kho (kể cả từ chưa học): chọn thì chỉ nối với tài liệu, không đổi lịch ôn.
   * Mẫu ngữ pháp chỉ thêm được khi có trong danh sách mẫu của kho.
   */
  import { backTo } from '../back-nav.js';
  import { patternName } from '../grammar-view.js';
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import SourceDocs from '../components/SourceDocs.svelte';
  import { lastProblem } from '../coach.js';

  let { id } = $props();

  // Mở lại tài liệu đã xem thì hiện ngay bản lần trước, rồi tải bản mới.
  // svelte-ignore state_referenced_locally
  const cached = peek(`/documents/${id}`);
  const fromCache = !!cached;

  let page = $state(cached ?? null);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);
  let selected = $state(new Set());
  let opened = $state(new Set());
  // Ứng viên đã hiện ít nhất một lần: chỉ ứng viên mới xuất hiện mới được chọn theo mặc định,
  // lựa chọn bạn đã thao tác giữ nguyên khi danh sách cập nhật.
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

  const SOURCE_LABEL = { paste: 'Dán chữ', text: 'Tệp chữ', pdf: 'PDF' };
  const selectableCount = $derived((page?.candidates ?? []).filter(selectable).length);
  const progressP = $derived(page?.progress.chunks ? page.progress.done / page.progress.chunks : 0);

  const groups = $derived(
    page
      ? GROUPS.map((g) => ({ ...g, list: page.candidates.filter((c) => c.group === g.key) })).filter((g) => g.list.length)
      : [],
  );
</script>



<a class="back" href="#/documents" onclick={(e) => backTo('#/documents', e)}>
  <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
  Tài liệu
</a>

{#if error}<p class="error">{error}</p>{/if}

{#if page}
  <header class="hero" class:reveal={!fromCache}>
    <p class="eyebrow">Tài liệu · {SOURCE_LABEL[page.source_kind] ?? page.source_kind}</p>
    <h1>{page.title}</h1>
    <p class="sub">
      {page.char_count.toLocaleString('vi-VN')} ký tự · {page.progress.chunks} đoạn
      {#if page.items.length} · {page.items.length} mục đã nối với tài liệu{/if}
    </p>
  </header>

  <!-- Ba bước, tô bước đang ở: 1 đã xong (tài liệu đã lưu); 2 là Coach rút ở nền; 3 là bạn chọn. -->
  {@const step2Done = page.progress.pending === 0}
  <ol class="steps" aria-label="Các bước xử lý tài liệu">
    <li class="done"><span class="n" aria-hidden="true">✓</span><span>Đã lưu tài liệu</span></li>
    <li class:done={step2Done} class:now={!step2Done}>
      <span class="n" aria-hidden="true">{step2Done ? '✓' : '2'}</span>
      <span>{brand.features.coach} rút từ và mẫu{#if !step2Done}{page.ai_enabled ? ' (đang chạy)' : ' (chờ kết nối)'}{/if}</span>
    </li>
    <li class:now={step2Done && page.candidates.length > 0 && !page.items.length} class:done={page.items.length > 0}>
      <span class="n" aria-hidden="true">{page.items.length ? '✓' : '3'}</span>
      <span>Sếp chọn mục vào ôn</span>
    </li>
  </ol>

  {#if page.progress.pending > 0}
    <div class="card flat progress-box">
      <div class="row between">
        <span class="small">
          {#if page.ai_enabled}
            {brand.features.coach} đang rút từ: xong {page.progress.done}/{page.progress.chunks} đoạn.
          {:else}
            {brand.features.coach} chưa kết nối: tài liệu đã lưu, {page.progress.pending} đoạn đang chờ và sẽ được rút ngay khi kết nối. <a href="#/ai-admin">Kiểm tra kết nối</a>
          {/if}
        </span>
        <span class="badge warn">{page.ai_enabled ? 'Đang rút' : 'Đang chờ'}</span>
      </div>
      <div class="progress" style="--p: {progressP}"></div>
    </div>
  {/if}

  {#if page.failed_jobs.length}
    <div class="card flat fail">
      <p class="error small">{page.failed_jobs.length} đoạn rút từ bị lỗi sau nhiều lần thử.</p>
      {#each page.failed_jobs as j (j.id)}
        <div class="small failed">
          <span class="muted">{lastProblem(j) ? `Lần trước: ${lastProblem(j)}.` : 'Đoạn này chưa rút được.'}</span>
          <button class="btn sm" type="button" onclick={() => retry(j.id)}>Thử lại</button>
        </div>
      {/each}
    </div>
  {/if}

  <details class="body-box">
    <summary>Xem nội dung tài liệu</summary>
    <pre class="ja body">{page.body}</pre>
  </details>

  {#if notice}<p class="msg" role="status">{notice}</p>{/if}

  {#if page.candidates.length === 0 && page.progress.pending === 0}
    <div class="card empty">
      <span class="empty-icon ja" aria-hidden="true">文</span>
      <h3>Không rút được từ hay mẫu nào</h3>
      <p>Tài liệu này chưa cho ra từ hoặc mẫu ngữ pháp nào để duyệt.</p>
    </div>
  {/if}

  {#each groups as g, gi (g.key)}
    <section class="grp" class:reveal={!fromCache} style="--i: {Math.min(gi, 6)}">
      <div class="section-head">
        <h2>{g.title} <span class="count">{g.list.length}</span></h2>
        {#if g.list.some(selectable)}
          <span class="gctl">
            <button class="btn link sm" type="button" onclick={() => toggleGroup(g.list, true)}>Chọn hết</button>
            <button class="btn link sm" type="button" onclick={() => toggleGroup(g.list, false)}>Bỏ chọn</button>
          </span>
        {/if}
      </div>
      <p class="note">{g.note}</p>
      <ul class="card cands">
        {#each g.list as c (c.id)}
          <li class:on={selected.has(c.id)} class:done={c.accepted_item_id}>
            <label class="pick" class:static={!selectable(c)}>
              {#if selectable(c)}
                <input class="cb" type="checkbox" checked={selected.has(c.id)} onchange={() => toggle(c.id)} />
              {:else}
                <span class="mark" class:ok={c.accepted_item_id} aria-hidden="true">
                  {#if c.accepted_item_id}
                    <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"><path d="m5 12 5 5 9-10" /></svg>
                  {/if}
                </span>
              {/if}
              <span class="main">
                <span class="line1">
                  {#if c.kind === 'grammar'}
                    <strong class="ja term">{c.pattern ? patternName(c.pattern, c.label_vi) : c.surface}</strong>
                  {:else}
                    <strong class="ja term">{c.dict_written ?? c.ai_written ?? c.surface}</strong>
                    <span class="ja muted">{c.dict_reading ?? c.ai_reading ?? ''}</span>
                  {/if}
                  {#if c.level}<span class="badge ok">N{c.level}</span>{/if}
                  {#if c.item_state}<span class="badge">{STATE_LABEL[c.item_state] ?? c.item_state}</span>{/if}
                  {#if c.accepted_item_id}<span class="badge ok">Đã thêm</span>{/if}
                </span>
                {#if c.kind !== 'grammar' && c.group === 'reading_mismatch'}
                  <span class="small warn-t">
                    AI đọc “<span class="ja">{c.ai_reading}</span>”, từ điển “<span class="ja">{c.dict_reading}</span>”{#if c.item_id}; đã có trong kho: chọn thì chỉ ghi nguồn{/if}
                  </span>
                {/if}
                {#if c.meanings.length}
                  <span class="small meaning">{c.meanings.slice(0, 3).join('; ')}</span>
                {/if}
                {#if c.context}
                  <span class="small ja ctx">{c.context}</span>
                {/if}
              </span>
            </label>
            {#if link(c) || hasDetails(c)}
              <div class="extra">
                {#if link(c)}<a class="btn link sm" href={link(c)}>Mở trang mẫu</a>{/if}
                {#if hasDetails(c)}
                  <button class="btn link sm" type="button" aria-expanded={opened.has(c.id)} onclick={() => toggleOpen(c.id)}>
                    {opened.has(c.id) ? 'Ẩn ví dụ và nguồn' : 'Xem ví dụ và nguồn'}
                  </button>
                {/if}
              </div>
              {#if opened.has(c.id)}
                <div class="details">
                  <SourceDocs documents={c.documents ?? []} />
                  {#each c.examples ?? [] as ex (ex.id)}
                    <div class="panel example">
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

  {#if selectableCount}
    <p class="note foot-note">Mục thêm từ tài liệu không tính vào giới hạn từ mới mỗi ngày.</p>
    <!-- Thanh hành động dính ở đáy (điện thoại: ngay trên thanh tab). -->
    <div class="bar" class:reveal={!fromCache}>
      <div class="bar-count">
        <strong>{selected.size}</strong>
        <span class="muted small">/ {selectableCount} mục đã chọn</span>
      </div>
      <button class="btn primary" type="button" disabled={busy || selected.size === 0} onclick={accept}>
        {busy ? 'Đang thêm…' : `Thêm ${selected.size} mục`}
      </button>
    </div>
  {/if}
{:else if !error}
  <!-- Khung chờ: đầu trang + hai khối ứng viên. -->
  <div aria-hidden="true">
    <div class="skeleton sk-eyebrow"></div>
    <div class="skeleton sk-h1"></div>
    <div class="skeleton sk-sub"></div>
    <div class="skeleton sk-block" style="margin-top: 28px"></div>
    <div class="skeleton sk-block" style="margin-top: 16px"></div>
  </div>
{/if}

<style>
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
    transition: color var(--dur-fast);
  }
  @media (hover: hover) {
    .back:hover {
      color: var(--theme);
    }
  }

  .hero {
    margin-bottom: 16px;
  }
  .hero .eyebrow {
    margin-bottom: 2px;
  }
  .hero h1 {
    margin: 0;
    font-size: var(--fs-2xl);
    letter-spacing: -0.02em;
  }
  .sub {
    margin: 6px 0 0;
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .sk-eyebrow {
    width: 90px;
    height: 12px;
    margin-top: 8px;
  }
  .sk-h1 {
    width: 60%;
    height: 32px;
    margin: 10px 0;
  }
  .sk-sub {
    width: 40%;
    height: 14px;
  }
  .sk-block {
    height: 200px;
  }

  .steps {
    list-style: none;
    margin: 0 0 14px;
    padding: 0;
    display: grid;
    gap: 6px;
    font-size: var(--fs-sm);
  }
  .steps li {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--muted);
  }
  .steps .n {
    flex: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    border: 1px solid var(--line-strong);
    font-size: var(--fs-xs);
    font-weight: 750;
  }
  .steps li.done .n {
    background: var(--theme-soft);
    border-color: transparent;
    color: var(--theme-ink);
  }
  .steps li.now {
    color: var(--text);
    font-weight: 650;
  }
  .steps li.now .n {
    background: var(--theme);
    border-color: var(--theme);
    color: #fff;
  }
  @media (min-width: 640px) {
    .steps {
      grid-template-columns: repeat(3, auto);
      justify-content: start;
      gap: 24px;
    }
  }
  .progress-box {
    display: grid;
    gap: 10px;
    margin-bottom: 12px;
  }
  .fail {
    margin-bottom: 12px;
  }
  .fail .error {
    margin: 0 0 4px;
  }
  .failed {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: space-between;
    margin-top: 4px;
  }

  /* Nội dung tài liệu: gập sẵn, mở khi cần. */
  .body-box {
    margin-bottom: 4px;
  }
  .body-box summary {
    display: flex;
    align-items: center;
    min-height: 44px;
    color: var(--theme);
    font-size: var(--fs-sm);
    font-weight: 600;
    cursor: pointer;
  }
  .body {
    margin: 0 0 8px;
    padding: 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    white-space: pre-wrap;
    max-height: 50vh;
    overflow: auto;
    font-size: 1rem;
    line-height: 1.7;
  }
  .msg {
    margin: 8px 0 0;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
    color: var(--theme-ink);
  }

  /* Nhóm ứng viên */
  .grp .section-head {
    flex-wrap: wrap;
    margin: 24px 0 2px;
    align-items: center;
  }
  .grp h2 {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .count {
    min-width: 24px;
    padding: 1px 8px;
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-xs);
    font-weight: 700;
    text-align: center;
  }
  .gctl {
    display: flex;
    gap: 0;
    margin-right: -8px;
  }
  .gctl .btn {
    white-space: nowrap;
    color: var(--theme);
    font-weight: 600;
  }
  .note {
    margin: 0 0 10px;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .foot-note {
    margin: 16px 0 0;
    text-align: center;
  }

  .cands {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: hidden;
  }
  .cands li {
    padding: 0 8px;
    transition: background-color var(--dur-fast);
  }
  .cands li + li {
    border-top: 1px solid var(--line);
  }
  .cands li.on {
    background: var(--theme-soft);
  }
  .cands li.done {
    opacity: 0.8;
  }
  .pick {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    padding: 12px 0;
    min-height: 56px;
    cursor: pointer;
  }
  .pick.static {
    cursor: default;
  }
  /* Ô chọn tự vẽ: 24px nhìn, vùng chạm là cả hàng. */
  .cb {
    appearance: none;
    -webkit-appearance: none;
    flex: none;
    width: 24px;
    height: 24px;
    margin: 1px 0 0;
    border: 2px solid var(--line-strong);
    border-radius: 8px;
    background: var(--card) center / 14px no-repeat;
    cursor: pointer;
    transition:
      background-color var(--dur-fast),
      border-color var(--dur-fast),
      transform var(--dur-fast) var(--ease-spring);
  }
  .cb:checked {
    border-color: var(--theme);
    background-color: var(--theme);
    background-image: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='white' stroke-width='3.4' stroke-linecap='round' stroke-linejoin='round'%3E%3Cpath d='m5 12 5 5 9-10'/%3E%3C/svg%3E");
  }
  .cb:active {
    transform: scale(0.88);
  }
  .cb:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
  }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    margin-top: 1px;
    border-radius: 8px;
    border: 2px dashed var(--line-strong);
    color: #fff;
  }
  .mark.ok {
    border: 0;
    background: var(--theme);
  }
  .main {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .line1 {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
  }
  .term {
    font-size: 1.2rem;
    font-weight: 700;
  }
  .meaning {
    color: var(--text);
  }
  .ctx {
    color: var(--muted);
  }
  .warn-t {
    color: var(--warn);
  }
  .extra {
    display: flex;
    flex-wrap: wrap;
    gap: 0 4px;
    margin: -6px 0 4px 28px;
  }
  .extra .btn {
    padding: 0 8px;
    color: var(--theme);
    font-weight: 600;
  }
  .details {
    display: grid;
    gap: 8px;
    margin: 0 0 12px 36px;
  }
  .example {
    display: grid;
    gap: 2px;
    background: var(--card);
  }

  /* Thanh hành động dính ở đáy */
  .bar {
    position: sticky;
    bottom: calc(var(--tabbar-space, 0px) + 10px);
    z-index: 5;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin-top: 12px;
    padding: 10px 10px 10px 18px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: color-mix(in srgb, var(--card) 92%, transparent);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    box-shadow: var(--shadow-lg);
  }
  .bar-count {
    display: flex;
    align-items: baseline;
    gap: 6px;
    white-space: nowrap;
  }
  .bar-count strong {
    font-size: var(--fs-xl);
    font-variant-numeric: tabular-nums;
  }
  .bar .btn {
    flex: none;
    min-width: 150px;
  }
</style>
