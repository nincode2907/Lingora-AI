<script>
  /**
   * Mẫu ngữ pháp theo cấp JLPT. Danh sách mẫu và cấp độ lấy từ nguồn đã nạp (AI không tự bịa danh
   * sách hay cấp độ). Chạm một mẫu để xem giải thích, mẫu cần biết trước, mẫu dễ nhầm và bài tập.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import Segmented from '../components/Segmented.svelte';
  import OriginBadge from '../components/OriginBadge.svelte';
  import { tileText, fold, matchesQuery, countsFor, translateButton, progressLine } from '../grammar-view.js';

  // Mở lại màn hình thì hiện ngay danh sách lần trước (chỉ bản «Tất cả»), rồi tải bản mới.
  const cached = peek('/grammar');
  const fromCache = !!cached;

  let data = $state(cached ?? null);
  let level = $state(0);
  let error = $state('');
  let busy = $state(false);
  // Tìm nhanh trong danh sách (lọc tại trình duyệt theo mẫu hoặc nghĩa, tiếng Việt lẫn tiếng Anh) và chỉ vẽ một phần đầu
  // để 526 mẫu không kéo dài trang: «Tất cả» chỉ hiện vài mẫu mỗi cấp, chọn cấp thì hiện từng đợt.
  let query = $state('');
  const GROUP_PREVIEW = 12;
  const PAGE = 36;
  let shown = $state(PAGE);

  async function load(silent = false) {
    if (!silent) busy = true;
    error = '';
    try {
      data = await api.grammar(level || null);
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function pick(l) {
    if (l === level) return;
    level = l;
    shown = PAGE;
    load();
  }

  onMount(() => load());

  // Dịch nhanh nghĩa ngắn và ghi chú (việc nền `grammar_gloss`): bấm chỉ xếp việc; khi còn việc đang
  // chạy thì hỏi tiến độ nhẹ tay (4 giây một lần, tạm nghỉ khi tab ẩn) và tải lại danh sách khi có mẫu mới dịch xong.
  const POLL_MS = 4000;
  let translating = $state(false);
  let ticking = false;
  const counts = $derived(countsFor(data?.translation, level));
  const button = $derived(translateButton(level, counts, translating, !!data?.ai_enabled));
  const progress = $derived(progressLine(counts, !!data?.ai_enabled, brand.features.coach));
  const polling = $derived(counts.in_flight > 0);

  async function translate() {
    translating = true;
    error = '';
    try {
      const r = await api.translateGrammar(level || null);
      data = { ...data, translation: r.translation, ai_enabled: r.ai_enabled };
    } catch (e) {
      error = e.message;
    } finally {
      translating = false;
    }
  }

  async function tick() {
    if (ticking || document.hidden) return;
    ticking = true;
    try {
      const t = await api.grammarTranslation();
      const before = data?.translation?.all?.translated ?? 0;
      if (data) data = { ...data, translation: t, ai_enabled: t.ai_enabled };
      if ((t.all?.translated ?? 0) !== before) await load(true);
    } catch {
      // Lần sau thử lại; lỗi mạng thoáng qua không đáng báo.
    } finally {
      ticking = false;
    }
  }

  $effect(() => {
    if (!polling) return;
    const timer = setInterval(tick, POLL_MS);
    return () => clearInterval(timer);
  });

  const total = $derived((data?.levels ?? []).reduce((n, l) => n + l.count, 0));
  const options = $derived([
    { value: 0, label: 'Tất cả', sub: total },
    ...(data?.levels ?? []).map((l) => ({ value: l.level, label: `N${l.level}`, sub: l.count })),
  ]);
  const q = $derived(fold(query).trim());
  // Có bản dịch nào chưa: quyết định câu chú thích của danh sách.
  const anyVi = $derived((data?.translation?.all?.translated ?? 0) > 0);
  // Có từ khoá thì lọc phẳng (không chia nhóm); không thì «Tất cả» chia nhóm theo cấp, chọn cấp thì một danh sách.
  const filtered = $derived.by(() => {
    const items = data?.items ?? [];
    return q ? items.filter((g) => matchesQuery(g, q)) : items;
  });
  const flat = $derived(!!q || !!level);
  const visible = $derived(filtered.slice(0, shown));
  const groups = $derived.by(() => {
    if (flat) return [];
    const by = new Map();
    for (const g of filtered) {
      const k = g.level ?? 0;
      if (!by.has(k)) by.set(k, []);
      by.get(k).push(g);
    }
    return [...by].map(([k, list]) => ({ key: k, level: k || null, items: list }));
  });
  $effect(() => {
    q;
    shown = PAGE;
  });
</script>

{#snippet tile(g, i)}
  {@const t = tileText(g)}
  <a
    class="card g"
    class:reveal={!fromCache && i < 9}
    style="--i: {Math.min(i, 8)}"
    href={href('grammar', String(g.id))}
  >
    <span class="ja pattern">{t.main}{#if t.label}<span class="qual">{t.label}{#if t.labelEn}<span class="en" title="Tiếng Anh, chưa dịch">EN</span>{/if}</span>{/if}</span>
    {#if t.meaning}<span class="meaning">{t.meaning}{#if t.meaningEn}<span class="en" title="Tiếng Anh từ OpenJLPT, chưa dịch">EN</span>{/if}</span>{/if}
    {#if g.scheduled || g.has_explanation}
      <span class="foot">
        {#if g.scheduled}<span class="badge ok">Trong lịch ôn</span>{/if}
        {#if g.has_explanation}<span class="badge">Có giải thích</span>{/if}
      </span>
    {/if}
  </a>
{/snippet}


<header class="page-head">
  <div>
    <h1>Ngữ pháp</h1>
    {#if data?.levels?.length}
      <p>{total} mẫu · {data.levels.length} cấp JLPT</p>
    {/if}
  </div>
  <a class="btn soft sm" href="#/lessons">Học theo bài</a>
</header>

{#if error}<p class="error">{error}</p>{/if}

{#if !data && !error}
  <div class="skeleton sk-seg" aria-hidden="true"></div>
  <div class="grid-auto" aria-hidden="true">
    {#each [0, 1, 2, 3, 4, 5, 6, 7, 8] as n (n)}
      <div class="skeleton sk-card"></div>
    {/each}
  </div>
{:else if data}
  {#if data.levels.length === 0}
    <section class="card empty">
      <span class="empty-icon ja" aria-hidden="true">文</span>
      <h2>Chưa có mẫu ngữ pháp nào trong kho</h2>
      <p>
        Danh sách mẫu theo cấp JLPT lấy từ OpenJLPT ({brand.features.coach} không tự bịa danh sách hay cấp độ) và hiện
        ở đây sau lần nạp dữ liệu gốc. Đã nạp xong mà vẫn trống thì xem trang “Nguồn dữ liệu” và log của container.
      </p>
      <a class="btn soft" href="#/sources">Xem nguồn dữ liệu</a>
    </section>
  {:else}
    {#if !data.ai_enabled}
      <p class="status">
        <i class="dot" aria-hidden="true"></i>
        <span>
          {brand.features.coach} chưa kết nối: mẫu vẫn xem và thêm vào lịch ôn được; giải thích tiếng Việt và bài tập sẽ được soạn khi
          kết nối. Giải thích sếp tự viết thì dùng được ngay. <a href="#/ai">Kiểm tra kết nối</a>
        </span>
      </p>
    {/if}

    <div class="filter">
      <Segmented {options} value={level} onchange={pick} label="Cấp độ" disabled={busy} minItem={84} />
      <div class="search">
        <input
          class="input"
          type="search"
          placeholder="Tìm mẫu hoặc nghĩa (は, vì, because…)"
          aria-label="Tìm mẫu ngữ pháp"
          bind:value={query}
        />
      </div>
    </div>
    <div class="translate">
      {#if !button.hidden}
        <button class="btn soft sm" type="button" disabled={button.disabled} onclick={translate}>{button.label}</button>
      {/if}
      <p class="muted small tr-line" aria-live="polite" class:warn={progress.kind === 'queued' || progress.kind === 'failed'}>
        {#if progress.kind === 'translating'}<i class="spin" aria-hidden="true"></i>{/if}
        {#if progress.text}<span>{progress.text}</span>{/if}
        {#if progress.done}<span class="done">{progress.done}</span>{/if}
      </p>
    </div>
    <p class="muted small note-en">
      {#if anyVi}
        <OriginBadge origin="ai" /> Nghĩa ngắn tiếng Việt do {brand.features.coach} dịch từ nghĩa của OpenJLPT nên có thể sai; mẫu chưa dịch
        hiện tiếng Anh (có dấu <span class="en">EN</span>). Giải thích đầy đủ xem trong từng mẫu.
      {:else}
        Chưa có bản dịch: danh sách đang hiện nghĩa tiếng Anh của OpenJLPT (dấu <span class="en">EN</span>). Bấm “Dịch” để
        {brand.features.coach} dịch nghĩa ngắn sang tiếng Việt; giải thích đầy đủ soạn khi mở từng mẫu.
      {/if}
    </p>

    <div class="lists" class:busy>
      {#if flat}
        {#if filtered.length === 0}
          <p class="card empty">Không có mẫu nào khớp “{query}”{level ? ` ở N${level}` : ''}.</p>
        {:else}
          <p class="muted small count">{filtered.length} mẫu{q ? ' khớp' : ''}</p>
          <div class="grid-auto">
            {#each visible as g, i (g.id)}{@render tile(g, i)}{/each}
          </div>
          {#if filtered.length > shown}
            <div class="more">
              <button class="btn soft" type="button" onclick={() => (shown += PAGE)}>
                Hiện thêm {Math.min(PAGE, filtered.length - shown)} mẫu ({filtered.length - shown} chưa hiện)
              </button>
            </div>
          {/if}
        {/if}
      {:else}
        {#each groups as grp (grp.key)}
          <section>
            <div class="section-head">
              <h2>{grp.level ? `N${grp.level}` : 'Chưa phân cấp'}</h2>
              <span class="muted small">{grp.items.length} mẫu</span>
            </div>
            <div class="grid-auto">
              {#each grp.items.slice(0, GROUP_PREVIEW) as g, i (g.id)}{@render tile(g, i)}{/each}
            </div>
            {#if grp.items.length > GROUP_PREVIEW && grp.level}
              <div class="more">
                <button class="btn soft sm" type="button" onclick={() => pick(grp.level)}>
                  Xem cả {grp.items.length} mẫu N{grp.level}
                </button>
              </div>
            {/if}
          </section>
        {/each}
      {/if}
    </div>
  {/if}
{/if}

<style>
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
    background: var(--warn);
  }
  .filter {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 14px;
    margin-bottom: 8px;
  }
  .search {
    flex: 1 1 240px;
    min-width: 0;
    max-width: 420px;
  }
  .translate {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    margin-bottom: 8px;
  }
  .tr-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 8px;
    margin: 0;
  }
  .tr-line.warn {
    color: var(--warn);
  }
  .tr-line .done {
    color: var(--muted);
  }
  .spin {
    width: 12px;
    height: 12px;
    border: 2px solid color-mix(in srgb, var(--theme) 25%, transparent);
    border-top-color: var(--theme);
    border-radius: 50%;
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .spin {
      animation: none;
    }
  }
  .note-en {
    margin: 0 0 14px;
  }
  /* Dấu «EN»: tiếng Anh gốc, chưa dịch; nhỏ và nhạt để không tranh với nội dung. */
  .en {
    display: inline-block;
    margin-left: 6px;
    padding: 0 4px;
    border: 1px solid var(--line);
    border-radius: 4px;
    font-family: system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif;
    font-size: 0.62rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    line-height: 1.4;
    vertical-align: 0.08em;
    color: var(--muted);
  }
  .count {
    margin: 0 0 8px;
  }
  .more {
    display: flex;
    justify-content: center;
    margin-top: 14px;
  }
  .sk-seg {
    width: min(100%, 504px);
    height: 54px;
    margin-bottom: 20px;
    border-radius: 14px;
  }
  .sk-card {
    height: 92px;
    border-radius: var(--radius);
  }
  .lists {
    transition: opacity var(--dur) var(--ease);
  }
  .lists.busy {
    opacity: 0.55;
  }
  .g {
    display: grid;
    align-content: start;
    gap: 2px;
    padding: 14px 16px;
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    padding-top: 6px;
  }
  .pattern {
    font-size: 1.45rem;
    font-weight: 700;
    line-height: 1.3;
    letter-spacing: -0.01em;
  }
  .qual {
    display: block;
    font-family: system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif;
    font-size: var(--fs-xs);
    font-weight: 600;
    letter-spacing: 0;
    color: var(--theme-ink);
  }
  .meaning {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
</style>
