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

  // Mở lại màn hình thì hiện ngay danh sách lần trước (chỉ bản «Tất cả»), rồi tải bản mới.
  const cached = peek('/grammar');
  const fromCache = !!cached;

  let data = $state(cached ?? null);
  let level = $state(0);
  let error = $state('');
  let busy = $state(false);

  async function load() {
    busy = true;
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
    load();
  }

  onMount(load);

  const total = $derived((data?.levels ?? []).reduce((n, l) => n + l.count, 0));
  const options = $derived([
    { value: 0, label: 'Tất cả', sub: total },
    ...(data?.levels ?? []).map((l) => ({ value: l.level, label: `N${l.level}`, sub: l.count })),
  ]);
  // «Tất cả» thì chia nhóm theo cấp, mỗi nhóm có tiêu đề riêng; chọn một cấp thì chỉ một lưới.
  const groups = $derived.by(() => {
    const items = data?.items ?? [];
    if (level) return [{ key: level, level, items }];
    const by = new Map();
    for (const g of items) {
      const k = g.level ?? 0;
      if (!by.has(k)) by.set(k, []);
      by.get(k).push(g);
    }
    return [...by].map(([k, list]) => ({ key: k, level: k || null, items: list }));
  });
  // Số thứ tự liền nhau qua các nhóm để nhịp hiện ra không bị bắt đầu lại.
  const offsets = $derived.by(() => {
    let n = 0;
    return groups.map((g) => {
      const o = n;
      n += g.items.length;
      return o;
    });
  });
</script>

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
        ở đây sau lần nạp dữ liệu gốc. Đã nạp xong mà vẫn trống thì xem trang «Nguồn dữ liệu» và log của container.
      </p>
      <a class="btn soft" href="#/sources">Xem nguồn dữ liệu</a>
    </section>
  {:else}
    {#if !data.ai_enabled}
      <p class="status">
        <i class="dot" aria-hidden="true"></i>
        <span>
          Chưa nối codex-server: mẫu vẫn xem và thêm vào lịch ôn được; giải thích tiếng Việt và bài tập sẽ được soạn khi
          nối. Giải thích tự viết thì dùng được ngay.
        </span>
      </p>
    {/if}

    <div class="filter">
      <Segmented {options} value={level} onchange={pick} label="Cấp độ" disabled={busy} minItem={84} />
    </div>

    <div class="lists" class:busy>
      {#each groups as grp, gi (grp.key)}
        <section>
          {#if !level}
            <div class="section-head">
              <h2>{grp.level ? `N${grp.level}` : 'Chưa phân cấp'}</h2>
              <span class="muted small">{grp.items.length} mẫu</span>
            </div>
          {/if}
          <div class="grid-auto">
            {#each grp.items as g, i (g.id)}
              <a
                class="card g"
                class:reveal={!fromCache}
                style="--i: {Math.min(offsets[gi] + i, 8)}"
                href={href('grammar', String(g.id))}
              >
                <span class="ja pattern">{g.pattern}</span>
                {#if g.meaning_en}<span class="meaning">{g.meaning_en}</span>{/if}
                {#if g.scheduled || g.has_explanation}
                  <span class="foot">
                    {#if g.scheduled}<span class="badge ok">Trong lịch ôn</span>{/if}
                    {#if g.has_explanation}<span class="badge">Có giải thích</span>{/if}
                  </span>
                {/if}
              </a>
            {/each}
          </div>
        </section>
      {/each}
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
    margin-bottom: 8px;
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
