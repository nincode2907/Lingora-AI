<script>
  /**
   * Mẫu ngữ pháp theo cấp JLPT. Danh sách mẫu và cấp độ lấy từ nguồn đã nạp (AI không tự bịa danh
   * sách hay cấp độ). Chạm một mẫu để xem giải thích, mẫu cần biết trước, mẫu dễ nhầm và bài tập.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';

  let data = $state(null);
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
    level = l;
    load();
  }

  onMount(load);
</script>

<h1>Ngữ pháp</h1>
{#if error}<p class="error">{error}</p>{/if}

{#if !data && !error}
  <p class="muted">Đang tải…</p>
{:else if data}
  {#if data.levels.length === 0}
    <section class="card">
      <p>Chưa có mẫu ngữ pháp nào trong kho.</p>
      <p class="muted small">
        Danh sách mẫu theo cấp JLPT lấy từ OpenJLPT ({brand.features.coach} không tự bịa danh sách hay cấp độ) và hiện
        ở đây sau lần nạp dữ liệu gốc. Đã nạp xong mà vẫn trống thì xem trang «Nguồn dữ liệu» và log của container.
      </p>
    </section>
  {:else}
    {#if !data.ai_enabled}
      <p class="ai off small">
        Chưa nối codex-server: mẫu vẫn xem và thêm vào lịch ôn được; giải thích tiếng Việt và bài tập sẽ được soạn khi
        nối. Giải thích tự viết thì dùng được ngay.
      </p>
    {/if}
    <div class="levels" role="tablist" aria-label="Cấp độ">
      <button class="btn" class:on={level === 0} disabled={busy} onclick={() => pick(0)}>Tất cả</button>
      {#each data.levels as l (l.level)}
        <button class="btn" class:on={level === l.level} disabled={busy} onclick={() => pick(l.level)}>
          N{l.level} <span class="muted small">{l.count}</span>
        </button>
      {/each}
    </div>
    <ul class="list">
      {#each data.items as g (g.id)}
        <li>
          <a href={href('grammar', String(g.id))}>
            <span class="ja pattern">{g.pattern}</span>
            {#if g.level}<span class="badge">N{g.level}</span>{/if}
            <span class="muted small meaning">{g.meaning_en ?? ''}</span>
            <span class="muted small state">
              {g.scheduled ? 'đang trong lịch ôn' : 'chưa vào lịch ôn'}{g.has_explanation ? '' : ' · chưa có giải thích'}
            </span>
          </a>
        </li>
      {/each}
    </ul>
    <p class="muted small">Muốn học theo bài: <a href="#/lessons">Bài học → Ngữ pháp</a>.</p>
  {/if}
{/if}

<style>
  .ai {
    background: #e7f6f1;
    border-radius: 10px;
    padding: 8px 10px;
  }
  .ai.off {
    background: #fff4dc;
  }
  .levels {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 10px 0;
  }
  .levels .on {
    background: var(--theme);
    border-color: var(--theme);
    color: #fff;
  }
  .levels .on .muted {
    color: #e7f6f1;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .list a {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 2px 8px;
    padding: 10px 12px;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 12px;
    text-decoration: none;
    color: var(--text);
    transition:
      border-color var(--dur-fast),
      transform var(--dur-fast) var(--ease);
  }
  .list a:active {
    transform: scale(0.99);
  }
  @media (hover: hover) {
    .list a:hover {
      border-color: var(--theme);
    }
  }
  /* Laptop: danh sách mẫu hai cột. */
  @media (min-width: 1024px) {
    .list {
      grid-template-columns: 1fr 1fr;
    }
  }
  .pattern {
    font-size: 1.15rem;
    font-weight: 600;
  }
  .meaning,
  .state {
    grid-column: 1 / -1;
  }
</style>
