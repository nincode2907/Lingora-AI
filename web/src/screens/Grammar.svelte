<script>
  /**
   * Mẫu ngữ pháp theo cấp JLPT hoặc theo nhóm chức năng (Grammar Studio). Danh sách mẫu và cấp độ lấy
   * từ nguồn đã nạp (AI không tự bịa danh sách hay cấp độ); nhóm chức năng thuộc danh sách cố định.
   * Các cách dùng của cùng một mẫu lõi (に có nhiều thẻ) được gom thành một cụm. Dịch hàng loạt và gắn
   * nhóm làm ở màn quản lý AI, không ở đây.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import Segmented from '../components/Segmented.svelte';
  import OriginBadge from '../components/OriginBadge.svelte';
  import { tileText, fold, matchesQuery, clusterByCore, groupSections } from '../grammar-view.js';

  // Quay lại màn hình (Back hay nút «Ngữ pháp») thì giữ cấp, cách xem, từ khoá đang chọn: lưu trong
  // sessionStorage của tab, không đưa lên máy chủ.
  const VIEW_KEY = 'lingora:grammar-list';
  const saved = (() => {
    try {
      return JSON.parse(sessionStorage.getItem(VIEW_KEY) ?? 'null') ?? {};
    } catch {
      return {};
    }
  })();

  // Mở lại màn hình thì hiện ngay danh sách lần trước của đúng cấp đó, rồi tải bản mới.
  const savedLevel = Number.isInteger(saved.level) ? saved.level : 0;
  const cached = peek(savedLevel ? `/grammar?level=${savedLevel}` : '/grammar');
  const fromCache = !!cached;

  let data = $state(cached ?? null);
  let level = $state(savedLevel);
  let error = $state('');
  let busy = $state(false);
  // Tìm nhanh trong danh sách (lọc tại trình duyệt theo mẫu hoặc nghĩa, tiếng Việt lẫn tiếng Anh) và chỉ vẽ một phần đầu
  // để 526 mẫu không kéo dài trang: «Tất cả» chỉ hiện vài mẫu mỗi cấp, chọn cấp thì hiện từng đợt.
  let query = $state(typeof saved.query === 'string' ? saved.query : '');
  const GROUP_PREVIEW = 12;
  const PAGE = 36;
  let shown = $state(Number.isInteger(saved.shown) && saved.shown > 0 ? saved.shown : PAGE);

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

  // Xem theo cấp JLPT hoặc theo nhóm chức năng.
  let view = $state(saved.view === 'group' ? 'group' : 'level');

  $effect(() => {
    const state = { level, view, query, shown };
    try {
      sessionStorage.setItem(VIEW_KEY, JSON.stringify(state));
    } catch {
      // Không lưu được (chế độ riêng tư): chỉ mất phần nhớ khi quay lại.
    }
  });
  const VIEW_OPTIONS = [
    { value: 'level', label: 'Theo cấp' },
    { value: 'group', label: 'Theo nhóm' },
  ];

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
  const flat = $derived(!!q || (!!level && view === 'level'));
  const visible = $derived(filtered.slice(0, shown));
  const groups = $derived.by(() => {
    if (flat) return [];
    if (view === 'group') {
      return groupSections(filtered, data?.groups).map((s) => ({ key: s.key || 'none', title: s.label, level: null, items: s.items }));
    }
    const by = new Map();
    for (const g of filtered) {
      const k = g.level ?? 0;
      if (!by.has(k)) by.set(k, []);
      by.get(k).push(g);
    }
    return [...by].map(([k, list]) => ({ key: k, title: k ? `N${k}` : 'Chưa phân cấp', level: k || null, items: list }));
  });
  const tagged = $derived((data?.items ?? []).some((g) => g.groups?.length));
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
    {#if g.scheduled || g.has_lesson || g.has_explanation}
      <span class="foot">
        {#if g.scheduled}<span class="badge ok">Trong lịch ôn</span>{/if}
        {#if g.has_lesson}<span class="badge">Có bài giảng</span>{:else if g.has_explanation}<span class="badge">Có giải thích</span>{/if}
      </span>
    {/if}
  </a>
{/snippet}

<!-- Cụm các cách dùng của cùng một mẫu lõi: một thẻ, mỗi cách dùng một dòng bấm được. -->
{#snippet cluster(c, i)}
  {#if c.items.length === 1}
    {@render tile(c.items[0], i)}
  {:else}
    <div class="card g cl" class:reveal={!fromCache && i < 9} style="--i: {Math.min(i, 8)}">
      <span class="ja pattern">{c.core}</span>
      <span class="muted small">{c.items.length} cách dùng</span>
      <ul class="uses">
        {#each c.items as g (g.id)}
          {@const t = tileText(g)}
          <li>
            <a href={href('grammar', String(g.id))}>
              <span class="use-l">{t.label || t.main}</span>
              {#if t.meaning}<span class="muted small use-m">{t.meaning}</span>{/if}
              {#if g.scheduled}<span class="badge ok">Ôn</span>{/if}
            </a>
          </li>
        {/each}
      </ul>
    </div>
  {/if}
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
          kết nối. Giải thích sếp tự viết thì dùng được ngay. <a href="#/ai-admin">Kiểm tra kết nối</a>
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
    <div class="view">
      <Segmented options={VIEW_OPTIONS} value={view} onchange={(v) => (view = v)} label="Cách xem" minItem={110} />
    </div>
    <p class="muted small note-en">
      {#if anyVi}
        <OriginBadge origin="ai" /> Nghĩa ngắn tiếng Việt do {brand.features.coach} dịch từ nghĩa của OpenJLPT nên có thể sai; mẫu chưa dịch
        hiện tiếng Anh (có dấu <span class="en">EN</span>). Bài giảng đầy đủ xem trong từng mẫu.
      {:else}
        Chưa có bản dịch: danh sách đang hiện nghĩa tiếng Anh của OpenJLPT (dấu <span class="en">EN</span>). Dịch hàng loạt ở
        <a href="#/ai-admin">màn Quản trị AI</a>; bài giảng đầy đủ soạn khi mở học từng mẫu.
      {/if}
      {#if view === 'group' && !tagged}
        Chưa mẫu nào được gắn nhóm: gắn hàng loạt ở <a href="#/ai-admin">màn Quản trị AI</a>.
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
          {@const clusters = clusterByCore(grp.items)}
          <section>
            <div class="section-head">
              <h2>{grp.title}</h2>
              <span class="muted small">{grp.items.length} mẫu</span>
            </div>
            <div class="grid-auto">
              {#each clusters.slice(0, level ? clusters.length : GROUP_PREVIEW) as c, i (c.core)}{@render cluster(c, i)}{/each}
            </div>
            {#if !level && clusters.length > GROUP_PREVIEW && grp.level}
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
  .view {
    max-width: 280px;
    margin: 4px 0 8px;
  }
  .cl {
    gap: 4px;
  }
  .uses {
    display: grid;
    gap: 2px;
    margin: 6px 0 0;
    padding: 0;
    list-style: none;
  }
  .uses a {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
    min-height: 36px;
    padding: 6px 8px;
    margin: 0 -8px;
    border-radius: 10px;
    color: inherit;
    text-decoration: none;
  }
  @media (hover: hover) {
    .uses a:hover {
      background: var(--surface-2);
    }
  }
  .use-l {
    font-weight: 600;
    color: var(--theme-ink);
  }
  .use-m {
    flex: 1 1 140px;
    min-width: 0;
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
