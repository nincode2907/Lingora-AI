<script>
  /**
   * Bài học: bạn chọn một cấp JLPT hoặc một chủ đề, app lấy từ trong dữ liệu JLPT rồi Lingora Coach
   * soạn nghĩa tiếng Việt và câu ví dụ ở nền. Chủ đề do Lingora Coach gắn cho từng từ.
   * Danh sách bài đã tạo là phần chính; khu «Tạo bài» mở ra từ nút ở đầu trang (mở sẵn khi chưa có bài).
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import KanjiExplore from '../components/KanjiExplore.svelte';

  // Lần mở lại màn hình thì hiện ngay dữ liệu lần trước, rồi vẫn tải bản mới.
  const cachedLessons = peek('/lessons');
  const fromCache = !!cachedLessons;

  let lessons = $state(cachedLessons?.lessons ?? null);
  let topics = $state(peek('/topics')?.topics ?? []);
  let jobs = $state(peek('/ai/jobs') ?? null);
  // Kho đã nạp sẵn (số từ, mẫu ngữ pháp, kanji): lấy từ thống kê nạp dữ liệu, chỉ đọc.
  let bank = $state(peek('/stats/coverage') ?? null);
  let aiEnabled = $state(cachedLessons?.ai_enabled ?? false);
  let wordsPerLesson = $state(cachedLessons?.words_per_lesson ?? 10);
  let busy = $state(false);
  let creating = $state('');
  let error = $state('');
  let notice = $state('');
  let tagLevel = $state(5);
  // Khu tạo bài chỉ mở sẵn khi chưa có bài nào; còn lại danh sách bài là nội dung chính, bấm «Tạo bài» để mở.
  let createOpen = $state(cachedLessons ? cachedLessons.lessons.length === 0 : false);
  let touched = false;

  // Còn việc AI đang chờ hoặc đang chạy (và đã nối codex-server) thì tải lại định kỳ để số việc và
  // số từ theo chủ đề cập nhật; hết việc thì dừng.
  const POLL_MS = 5000;
  let timer = null;
  let closed = false;

  function pollWhileWaiting() {
    clearTimeout(timer);
    const waiting = aiEnabled && jobs && jobs.counts.pending + jobs.counts.running > 0;
    if (waiting && !closed) timer = setTimeout(load, POLL_MS);
  }

  async function load() {
    try {
      const [l, t, j, b] = await Promise.all([
        api.lessons(),
        api.topics(),
        api.aiJobs(),
        api.coverage().catch(() => null),
      ]);
      bank = b ?? bank;
      lessons = l.lessons;
      aiEnabled = l.ai_enabled;
      wordsPerLesson = l.words_per_lesson;
      topics = t.topics;
      jobs = j;
      // Chưa có bài nào thì mở sẵn khu tạo bài (trừ khi bạn đã tự đóng/mở).
      if (!touched && lessons.length === 0) createOpen = true;
    } catch (e) {
      error = e.message;
      lessons ??= [];
    }
    pollWhileWaiting();
  }

  async function create(body, key) {
    busy = true;
    creating = key;
    error = '';
    try {
      const page = await api.createLesson(body);
      location.hash = `#/lesson/${page.id}`;
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
      creating = '';
    }
  }

  async function tag() {
    busy = true;
    error = '';
    notice = '';
    try {
      const out = await api.tagTopics(Number(tagLevel));
      notice = out.queued
        ? `Đã xếp ${out.queued} việc gắn chủ đề cho từ N${out.level}; ${brand.features.coach} làm ở nền.`
        : `Mọi từ N${out.level} đã có chủ đề (hoặc đang chờ gắn).`;
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function toggleCreate() {
    touched = true;
    createOpen = !createOpen;
  }

  // Màn rộng (≥ 1024px): khung tạo bài luôn mở ở cột phụ; điện thoại thì thu gọn được.
  let isWide = $state(false);
  let createEl = $state(null);
  function openCreate() {
    touched = true;
    createOpen = true;
    createEl?.scrollIntoView({ behavior: 'smooth', block: 'center' });
  }

  onMount(() => {
    const mq = window.matchMedia('(min-width: 1024px)');
    const sync = () => (isWide = mq.matches);
    sync();
    mq.addEventListener('change', sync);
    load();
    return () => {
      closed = true;
      clearTimeout(timer);
      mq.removeEventListener('change', sync);
    };
  });

  const fmt = (n) => (n ?? 0).toLocaleString('vi-VN');
  // Số từ và mẫu ngữ pháp theo từng cấp, N5 trước.
  const levelRows = $derived(
    [5, 4, 3, 2, 1].map((lv) => ({
      lv,
      words: bank?.import?.jlpt?.find((j) => j.level === lv)?.matched ?? 0,
      grammar: bank?.import?.grammar?.by_level?.[lv] ?? 0,
    })),
  );
  const maxWords = $derived(Math.max(1, ...levelRows.map((r) => r.words)));

  const scheduledCount = $derived((lessons ?? []).filter((l) => l.scheduled_at).length);
  const topicsWithWords = $derived(topics.filter((t) => t.words > 0));
  const unit = (l) => (l.item_kind === 'grammar' ? 'mẫu' : 'từ');
  const eyebrow = (l) =>
    [l.item_kind === 'grammar' ? 'Ngữ pháp' : 'Từ vựng', l.jlpt_level ? `N${l.jlpt_level}` : '', l.topic ?? '']
      .filter(Boolean)
      .join(' · ');
</script>

<header class="page-head">
  <div>
    <h1>Bài học</h1>
    {#if lessons}
      <p>
        {#if lessons.length}
          {lessons.length} bài sếp đã tạo · {scheduledCount} bài đã vào lịch ôn
        {:else}
          Sếp chưa tạo bài nào
        {/if}
      </p>
    {/if}
  </div>
  <button
    class="btn toggle"
    class:primary={!createOpen}
    class:soft={createOpen}
    aria-expanded={createOpen}
    aria-controls="create-lesson"
    onclick={toggleCreate}
  >
    <svg class="plus" class:x={createOpen} viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true">
      <path d="M12 5v14M5 12h14" />
    </svg>
    {createOpen ? 'Thu gọn' : 'Tạo bài'}
  </button>
</header>

<!-- Giải thích mô hình: kho đã nạp sẵn, bài là lô nhỏ do bạn tạo, từ mới cũng đến mỗi ngày. -->
<p class="explain">
  Kho từ và ngữ pháp JLPT đã nạp sẵn{#if bank}: {fmt(bank.counts.words)} từ, {fmt(bank.import.grammar?.imported)} mẫu ngữ pháp{/if}.
  Mỗi lần bấm <strong>Tạo bài</strong> là một lô khoảng {wordsPerLesson} từ chưa học (hoặc vài mẫu ngữ pháp) lấy ra từ kho, nên số bài ít không có nghĩa là thiếu dữ liệu.
  Từ mới cũng đến mỗi ngày qua <a href="#/">“Học mới” ở Hôm nay</a>.
</p>

{#if error}<p class="error">{error}</p>{/if}
{#if notice}<p class="msg">{notice}</p>{/if}

{#if jobs}
  <p class="status" class:off={!aiEnabled}>
    <i class="dot" aria-hidden="true"></i>
    {#if aiEnabled}
      <span>
        {brand.features.coach} đang soạn nghĩa và câu ví dụ ở nền: {jobs.counts.pending + jobs.counts.running} việc chờ{#if jobs.counts.failed}, {jobs.counts.failed} việc cần thử lại{/if}.
        <a href="#/ai">Xem Coach</a>
      </span>
    {:else}
      <span>
        {brand.features.coach} chưa kết nối: bài vẫn tạo và học được ngay từ dữ liệu JLPT; nghĩa tiếng Việt và câu ví dụ sẽ được soạn khi kết nối.
        <a href="#/ai-admin">Kiểm tra kết nối</a>
      </span>
    {/if}
  </p>
{/if}

<div class="layout-main-side lessons-layout">
  <div class="main-col">
    {#if lessons === null}
      <!-- Khung chờ đúng hình dạng các thẻ bài. -->
      <div class="grid-auto" aria-hidden="true">
        {#each [0, 1, 2, 3] as n (n)}
          <div class="skeleton sk-card"></div>
        {/each}
      </div>
    {:else if lessons.length}
      <div class="grid-auto">
        {#each lessons as l, i (l.id)}
          <a class="card lesson" class:reveal={!fromCache} style="--i: {Math.min(i, 8)}" href={`#/lesson/${l.id}`}>
            <span class="glyph ja" class:grammar={l.item_kind === 'grammar'} aria-hidden="true">
              {l.item_kind === 'grammar' ? '文' : '語'}
            </span>
            <span class="body">
              <span class="eyebrow">{eyebrow(l)}</span>
              <strong class="title">{l.title}</strong>
              <span class="meta">
                <span class="muted small">{l.word_count} {unit(l)}</span>
                {#if l.scheduled_at}
                  <span class="badge ok">Đã vào lịch ôn</span>
                {:else}
                  <span class="badge">Chưa vào lịch ôn</span>
                {/if}
              </span>
            </span>
            <svg class="chev" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
              <path d="m9 6 6 6-6 6" />
            </svg>
          </a>
        {/each}
        {#if lessons.length < 6}
          <!-- Ít bài: gợi ý tạo tiếp để không có cảm giác «nhập thiếu». -->
          <button class="more-tile" type="button" onclick={openCreate}>
            <span class="plus-ico" aria-hidden="true">+</span>
            <span class="mt">
              <strong>Tạo bài tiếp theo</strong>
              <span class="muted small">Lấy thêm {wordsPerLesson} từ chưa học từ kho</span>
            </span>
          </button>
        {/if}
      </div>
    {:else}
      <div class="card empty">
        <span class="empty-icon ja" aria-hidden="true">語</span>
        <h2>Sếp chưa tạo bài nào</h2>
        <p>
          Kho từ đã sẵn sàng. Chọn một cấp hoặc chủ đề ở khung “Tạo bài mới” để lấy lô {wordsPerLesson} từ đầu tiên.
        </p>
        <button class="btn primary" type="button" onclick={openCreate}>Chọn cấp để tạo bài</button>
      </div>
    {/if}

    {#if bank}
      <section class="card bank" aria-labelledby="bank-h">
        <h2 id="bank-h">Kho của sếp</h2>
        <p class="hint">Đã nạp sẵn từ các danh sách JLPT, chưa cần nhập gì thêm.</p>
        <ul class="rows">
          {#each levelRows as r (r.lv)}
            <li>
              <span class="lv-name">N{r.lv}</span>
              <span class="bar progress" style="--p: {r.words / maxWords}" aria-hidden="true"></span>
              <span class="cnt"><strong>{fmt(r.words)}</strong> từ{#if r.grammar}{' · '}{r.grammar} mẫu{/if}</span>
            </li>
          {/each}
        </ul>
        <p class="total muted small">
          Tổng {fmt(bank.counts.words)} từ, {fmt(bank.import.grammar?.imported)} mẫu ngữ pháp, {fmt(bank.counts.kanji)} chữ kanji.
          <a href="#/sources">Nguồn dữ liệu</a>
        </p>
      </section>
    {/if}

    <section class="card" aria-label="Chữ Hán">
      <KanjiExplore />
    </section>
  </div>

  <div class="side-col">
    <!-- Khu tạo bài: điện thoại trượt mở bằng nút ở đầu trang; màn rộng luôn mở. -->
    <div class="drawer create-wrap" class:open={createOpen || isWide} id="create-lesson" inert={!createOpen && !isWide} bind:this={createEl}>
      <div class="drawer-in">
        <section class="card create">
          <h2 class="create-title">Tạo bài mới</h2>
          <div class="create-grid">
            <div class="part">
              <h3>Từ vựng theo cấp</h3>
              <p class="hint">Mỗi bài {wordsPerLesson} từ chưa học, từ thông dụng trước.</p>
              <div class="levels">
                {#each [5, 4, 3, 2, 1] as level (level)}
                  <button class="lv" disabled={busy} onclick={() => create({ level }, `w${level}`)}>
                    {creating === `w${level}` ? '…' : `N${level}`}
                  </button>
                {/each}
              </div>
            </div>

            <div class="part">
              <h3>Ngữ pháp theo cấp</h3>
              <p class="hint">
                Mỗi bài vài mẫu chưa học, theo thứ tự của danh sách.
                <a href="#/grammar">Xem tất cả mẫu</a>
              </p>
              <div class="levels">
                {#each [5, 4, 3, 2, 1] as level (level)}
                  <button class="lv" disabled={busy} onclick={() => create({ grammar_level: level }, `g${level}`)}>
                    {creating === `g${level}` ? '…' : `N${level}`}
                  </button>
                {/each}
              </div>
            </div>

            <div class="part">
              <h3>Theo chủ đề</h3>
              {#if topicsWithWords.length}
                <div class="chips topics">
                  {#each topicsWithWords as t (t.slug)}
                    <button class="topic" disabled={busy} onclick={() => create({ topic: t.slug }, `t${t.slug}`)}>
                      {t.name} <span class="n">{t.words}</span>
                    </button>
                  {/each}
                </div>
              {:else}
                <p class="hint">Chưa có từ nào được gắn chủ đề. Chủ đề do {brand.features.coach} gắn cho từng từ.</p>
              {/if}
              <details class="tagbox">
                <summary>Nhờ {brand.features.coach} gắn chủ đề cho từ</summary>
                <div class="tag">
                  <select class="input" bind:value={tagLevel} aria-label="Cấp cần gắn chủ đề">
                    {#each [5, 4, 3, 2, 1] as level (level)}
                      <option value={level}>N{level}</option>
                    {/each}
                  </select>
                  <button class="btn" disabled={busy} onclick={tag}>Gắn chủ đề</button>
                </div>
              </details>
            </div>
          </div>
        </section>
      </div>
    </div>

  </div>
</div>

<style>
  .plus {
    transition: transform var(--dur) var(--ease-spring);
  }
  .plus.x {
    transform: rotate(45deg);
  }

  .explain {
    max-width: 72ch;
    margin: 0 0 14px;
    font-size: var(--fs-sm);
    line-height: 1.55;
    color: var(--muted);
  }
  .explain strong {
    color: var(--text);
  }
  .msg {
    margin: 0 0 12px;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
    color: var(--theme-ink);
  }

  /* Dòng trạng thái AI: nhẹ, không thành khối cảnh báo to. */
  .status {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    margin: 0 0 16px;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .status .dot {
    flex: none;
    width: 8px;
    height: 8px;
    margin-top: 7px;
    border-radius: 50%;
    background: var(--theme);
  }
  .status.off .dot {
    background: var(--warn);
  }

  /* Trượt mở/đóng bằng hàng lưới 0fr → 1fr (không đo chiều cao). */
  .drawer {
    display: grid;
    grid-template-rows: 0fr;
    margin-bottom: 0;
    transition:
      grid-template-rows var(--dur-slow) var(--ease-out),
      margin var(--dur-slow) var(--ease-out);
  }
  .drawer.open {
    grid-template-rows: 1fr;
    margin-bottom: 20px;
  }
  .drawer-in {
    min-height: 0;
    overflow: hidden;
    /* chừa chỗ cho bóng của thẻ khi đang mở */
    margin: -4px;
    padding: 4px;
  }
  .drawer:not(.open) .drawer-in {
    visibility: hidden;
    transition: visibility 0s var(--dur-slow);
  }

  .create {
    padding: 16px;
  }
  .create-title {
    margin: 0 0 14px;
    font-size: var(--fs-lg);
  }
  .create-grid {
    display: grid;
    gap: 22px;
  }
  .part {
    display: flex;
    flex-direction: column;
  }
  .part .levels {
    margin-top: auto;
  }
  .part h3 {
    margin: 0 0 2px;
    font-size: var(--fs-md);
  }
  .hint {
    margin: 0 0 12px;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .levels {
    display: grid;
    grid-template-columns: repeat(5, minmax(0, 1fr));
    gap: 8px;
  }
  .lv {
    min-height: 52px;
    padding: 0;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--card);
    color: var(--theme-ink);
    font: inherit;
    font-size: var(--fs-lg);
    font-weight: 750;
    cursor: pointer;
    touch-action: manipulation;
    transition:
      transform var(--dur-fast) var(--ease),
      background-color var(--dur-fast),
      border-color var(--dur-fast),
      box-shadow var(--dur) var(--ease);
  }
  .lv:not(:disabled):active {
    transform: scale(0.94);
  }
  .lv:disabled {
    opacity: 0.55;
    cursor: default;
  }
  @media (hover: hover) {
    .lv:not(:disabled):hover {
      background: var(--theme-soft);
      border-color: var(--theme);
      transform: translateY(-1px);
    }
  }
  .topics {
    gap: 6px;
  }
  .topic {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 44px;
    padding: 0 8px 0 14px;
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    background: var(--card);
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 600;
    cursor: pointer;
    transition:
      transform var(--dur-fast) var(--ease),
      background-color var(--dur-fast),
      border-color var(--dur-fast);
  }
  .topic .n {
    min-width: 26px;
    padding: 1px 7px;
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
    text-align: center;
  }
  .topic:not(:disabled):active {
    transform: scale(0.96);
  }
  .topic:disabled {
    opacity: 0.55;
  }
  @media (hover: hover) {
    .topic:not(:disabled):hover {
      border-color: var(--theme);
      background: var(--theme-soft);
    }
  }
  .tagbox {
    margin-top: 12px;
  }
  .tagbox summary {
    display: flex;
    align-items: center;
    min-height: 44px;
    color: var(--theme);
    font-size: var(--fs-sm);
    font-weight: 600;
    cursor: pointer;
  }
  .tag {
    display: flex;
    gap: 8px;
    padding-top: 4px;
  }
  .tag select {
    width: 96px;
    flex: none;
  }
  .tag .btn {
    flex: 1;
  }

  /* Bố cục: điện thoại và máy tính bảng xếp một cột (khung tạo bài trước danh sách, «Kho của bạn» sau);
     máy rộng thì danh sách ở cột chính, tạo bài và kho ở cột phụ. */
  .main-col,
  .side-col {
    display: contents;
  }
  .create-wrap {
    order: -1;
  }
  .lessons-layout {
    gap: 0;
  }
  .lessons-layout > :global(*),
  .main-col > :global(*),
  .side-col > :global(*) {
    min-width: 0;
  }
  .bank {
    margin-top: 20px;
  }
  /* Máy tính bảng: ba phần tạo bài cạnh nhau. */
  @media (min-width: 700px) and (max-width: 1023.98px) {
    .create-grid {
      grid-template-columns: repeat(3, minmax(0, 1fr));
      gap: 0;
    }
    .part {
      padding: 0 20px;
      border-left: 1px solid var(--line);
    }
    .part:first-child {
      padding-left: 0;
      border-left: 0;
    }
    .part:last-child {
      padding-right: 0;
    }
  }
  @media (min-width: 1024px) {
    .toggle {
      display: none;
    }
    .lessons-layout {
      gap: 24px;
    }
    .main-col,
    .side-col {
      display: grid;
      gap: 20px;
      align-content: start;
      min-width: 0;
    }
    .side-col {
      position: sticky;
      top: calc(var(--topbar-h) + 24px);
    }
    .drawer.create-wrap {
      order: 0;
      margin-bottom: 0;
    }
    .drawer-in {
      visibility: visible !important;
    }
    .bank {
      margin-top: 0;
    }
  }

  .hint a {
    font-weight: 600;
  }

  /* «Kho của bạn»: số từ từng cấp, thanh mảnh theo tỉ lệ */
  .bank h2 {
    margin: 0 0 2px;
    font-size: var(--fs-lg);
  }
  .rows {
    list-style: none;
    margin: 0 0 12px;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .rows li {
    display: grid;
    grid-template-columns: 34px minmax(40px, 1fr) 132px;
    align-items: center;
    gap: 10px;
    font-size: var(--fs-sm);
  }
  .lv-name {
    font-weight: 750;
    color: var(--theme-ink);
  }
  .rows .bar {
    height: 6px;
  }
  .cnt {
    text-align: right;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .cnt strong {
    color: var(--text);
  }
  .total {
    margin: 0;
  }

  /* Ô gợi ý tạo tiếp khi mới có ít bài */
  .more-tile {
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 92px;
    padding: 14px 16px;
    border: 1.5px dashed var(--line-strong);
    border-radius: var(--radius);
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition:
      border-color var(--dur-fast),
      background-color var(--dur-fast);
  }
  .more-tile:active {
    background: var(--theme-soft);
  }
  @media (hover: hover) {
    .more-tile:hover {
      border-color: var(--theme);
      background: var(--theme-soft);
    }
  }
  .plus-ico {
    flex: none;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 14px;
    background: var(--theme-soft);
    color: var(--theme);
    font-size: 1.6rem;
    font-weight: 600;
  }
  .mt {
    display: grid;
    gap: 2px;
  }

  /* ---- Thẻ bài ---- */
  .sk-card {
    height: 92px;
    border-radius: var(--radius);
  }
  .lesson {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 14px 14px 16px;
  }
  .glyph {
    flex: none;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 14px;
    background: var(--theme-soft);
    color: var(--theme);
    font-size: 1.45rem;
    font-weight: 600;
  }
  .glyph.grammar {
    background: color-mix(in srgb, var(--accent) 22%, #fff);
    color: var(--theme-ink);
  }
  .body {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .body .eyebrow {
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .title {
    font-size: var(--fs-md);
    line-height: 1.3;
    letter-spacing: -0.01em;
    text-wrap: balance;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
  }
  .chev {
    flex: none;
    color: var(--faint);
    transition:
      transform var(--dur) var(--ease),
      color var(--dur-fast);
  }
  @media (hover: hover) {
    .lesson:hover .chev {
      color: var(--theme);
      transform: translateX(3px);
    }
  }
</style>
