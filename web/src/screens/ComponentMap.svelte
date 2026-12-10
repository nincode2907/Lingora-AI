<script>
  /** Bản đồ thành phần: mọi chữ kanji chứa một thành phần (bộ), mỗi chữ kèm âm Hán Việt và nghĩa. */
  import { onMount } from 'svelte';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';

  let { ch } = $props();

  // Mở lại thì hiện ngay bản lần trước (chỉ bản rút gọn), rồi tải bản mới.
  // svelte-ignore state_referenced_locally
  const cached = peek(`/components/${encodeURIComponent(ch)}`);
  const fromCache = !!cached;

  let data = $state(cached ?? null);
  let error = $state('');
  let loading = $state(false);

  async function load(all) {
    loading = true;
    error = '';
    try {
      data = await api.component(ch, all);
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }

  // Không có lịch sử (mở thẳng đường dẫn) thì về danh sách bài.
  function back() {
    if (history.length > 1) history.back();
    else location.hash = '#/lessons';
  }

  onMount(() => load(false));
</script>

<button class="back" type="button" onclick={back}>
  <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
  Quay lại
</button>

{#if error && !data}
  <p class="error">{error}</p>
{:else if !data}
  <!-- Khung chờ: đầu trang + lưới ô chữ. -->
  <div aria-hidden="true">
    <div class="skeleton sk-hero"></div>
    <div class="grid" style="margin-top: 20px">
      {#each Array(12) as _, n (n)}
        <div class="skeleton sk-cell"></div>
      {/each}
    </div>
  </div>
{:else}
  <header class="hero card raised" class:reveal={!fromCache}>
    <div class="comp ja" aria-hidden="true">{data.component}</div>
    <div class="info">
      <p class="eyebrow">Bản đồ thành phần</p>
      <h1>Các chữ có thành phần <span class="ja">{data.component}</span></h1>
      <p class="count">
        Cùng một mảnh thì thường gợi nhớ cho nhau: học một chữ, sếp nhận ra mảnh chung ở những chữ còn lại.
        Dữ liệu cấu tạo lấy từ KRADFILE.
      </p>
      <div class="facts">
        <span class="fact"><strong>{data.total}</strong> chữ chứa mảnh này</span>
        <span class="fact"><strong>{data.priority_total}</strong> chữ thường gặp (jōyō hoặc có trong từ JLPT)</span>
      </div>
      {#if data.has_kanji_page}
        <a class="btn soft sm" href={href('kanji', data.component)}>
          Xem chữ <span class="ja">{data.component}</span>
        </a>
      {/if}
    </div>
  </header>

  {#if !data.showing_all}
    <p class="muted small shown-note">Đang hiện {data.cells.length} chữ thường gặp trước; ô mờ hơn là chữ ít gặp.</p>
  {/if}

  <div class="grid">
    {#each data.cells as c, i (c.ch)}
      <a
        class="card cell"
        class:dim={!c.priority}
        class:reveal={!fromCache}
        style="--i: {Math.min(i, 10)}"
        href={href('kanji', c.ch)}
      >
        <span class="ch ja">{c.ch}</span>
        <span class="hv">{c.han_viet[0] ?? '—'}</span>
        <span class="mean">{c.meaning ?? ''}</span>
      </a>
    {/each}
  </div>

  {#if !data.showing_all && data.total > data.cells.length}
    <div class="more">
      <button class="btn" disabled={loading} onclick={() => load(true)}>
        {loading ? 'Đang tải…' : `Xem tất cả ${data.total} chữ`}
      </button>
    </div>
  {/if}
{/if}

<style>
  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 44px;
    margin: -8px 0 4px -6px;
    padding: 0 10px 0 4px;
    border: 0;
    border-radius: 10px;
    background: none;
    color: var(--muted);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
    transition: color var(--dur-fast);
  }
  @media (hover: hover) {
    .back:hover {
      color: var(--theme);
    }
  }

  .hero {
    display: flex;
    gap: 18px;
    align-items: center;
    padding: 18px;
    margin-bottom: 20px;
    background: linear-gradient(180deg, var(--theme-soft), var(--card) 80%);
  }
  .comp {
    flex: none;
    display: grid;
    place-items: center;
    width: 92px;
    height: 92px;
    border-radius: var(--radius);
    background: var(--card);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-sm);
    font-size: 3.8rem;
    line-height: 1;
  }
  .info {
    min-width: 0;
    display: grid;
    justify-items: start;
    gap: 4px;
  }
  .info .eyebrow {
    margin: 0;
  }
  .info h1 {
    margin: 0;
    font-size: var(--fs-xl);
    letter-spacing: -0.01em;
  }
  .count {
    margin: 0 0 6px;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 8px;
    margin: 2px 0 8px;
  }
  .fact {
    padding: 4px 12px;
    border: 1px solid var(--line);
    border-radius: 999px;
    background: color-mix(in srgb, var(--card) 85%, transparent);
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .fact strong {
    color: var(--theme-ink);
    font-variant-numeric: tabular-nums;
  }
  .shown-note {
    margin: -8px 0 12px;
  }
  @media (min-width: 768px) {
    .comp {
      width: 150px;
      height: 150px;
      font-size: 6.4rem;
    }
    .info h1 {
      font-size: var(--fs-2xl);
    }
  }
  @media (min-width: 1024px) {
    .hero {
      gap: 32px;
      padding: 28px 32px;
      background:
        radial-gradient(120% 140% at 0% 0%, color-mix(in srgb, var(--accent) 16%, transparent), transparent 60%),
        linear-gradient(180deg, var(--theme-soft), var(--card) 85%);
    }
    .comp {
      width: 180px;
      height: 180px;
      font-size: 7.6rem;
      border-radius: var(--radius-lg);
    }
  }
  @media (max-width: 479.98px) {
    .hero {
      align-items: flex-start;
    }
    .comp {
      width: 72px;
      height: 72px;
      font-size: 3rem;
    }
  }

  .sk-hero {
    height: 130px;
    border-radius: var(--radius);
  }
  .sk-cell {
    height: 112px;
    border-radius: var(--radius-sm);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    gap: 10px;
  }
  .cell {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 2px;
    min-height: 112px;
    padding: 12px 6px 10px;
    border-radius: var(--radius-sm);
    text-align: center;
    overflow: hidden;
  }
  .cell.dim {
    background: var(--surface-2);
  }
  .cell.dim .ch {
    opacity: 0.7;
  }
  .ch {
    font-size: 2.2rem;
    line-height: 1.15;
  }
  .hv {
    font-size: var(--fs-xs);
    font-weight: 700;
    letter-spacing: 0.02em;
    color: var(--theme-ink);
    text-transform: uppercase;
  }
  .mean {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    font-size: var(--fs-xs);
    line-height: 1.3;
    color: var(--muted);
  }
  .more {
    display: flex;
    justify-content: center;
    margin-top: 20px;
  }
</style>
