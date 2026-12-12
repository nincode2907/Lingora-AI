<script>
  /**
   * Khám phá chữ Hán: chữ gợi ý (cùng thành phần với chữ sếp đã học), ô tra chữ, lối vào bản đồ thành
   * phần. Trước nằm ở màn Hôm nay; nay ở «Bài học» để Hôm nay chỉ còn việc của ngày.
   */
  import { onMount } from 'svelte';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import OriginBadge from './OriginBadge.svelte';

  const cachedSugg = peek('/kanji/suggestions')?.suggestions ?? null;
  let suggestions = $state(cachedSugg);
  let lookup = $state('');

  onMount(async () => {
    try {
      suggestions = (await api.kanjiSuggestions()).suggestions;
    } catch {
      suggestions = suggestions ?? [];
    }
  });

  function openKanji(event) {
    event.preventDefault();
    const ch = [...lookup.trim()][0];
    if (ch) location.hash = href('kanji', ch);
  }
</script>

<!-- Hàng phụ: chữ Hán gợi ý và tra chữ, nhẹ hơn kế hoạch. -->
<section class="kanji-zone" aria-label="Chữ Hán">
  <div class="kz-head">
    <div>
      <h2>Chữ Hán gợi ý</h2>
      <p class="muted small">Cùng thành phần với chữ sếp đã học. Bấm vào chữ rồi chọn “Luyện tập chữ này”.</p>
    </div>
    <form class="lookup" onsubmit={openKanji}>
      <input
        class="input ja"
        bind:value={lookup}
        placeholder="Tra chữ, ví dụ 学"
        maxlength="4"
        autocomplete="off"
        aria-label="Chữ Hán cần tra"
      />
      <button class="btn" type="submit">Mở</button>
    </form>
  </div>

  {#if suggestions === null}
    <ul class="tiles" aria-hidden="true">
      {#each [0, 1, 2, 3, 4] as n (n)}<li class="skeleton tile-sk"></li>{/each}
    </ul>
  {:else if suggestions.length}
    <ul class="tiles">
      {#each suggestions.slice(0, 5) as g, i (g.ch)}
        <li class:reveal={cachedSugg === null} style="--i: {i + 1}">
          <a class="tile" href={href('kanji', g.ch)} title={g.reason}>
            <span class="ja kanji">{g.ch}</span>
            <span class="tile-text">
              <!-- Âm Hán Việt chỉ do AI đoán không hiện ở đây (học); xem và sửa ở trang chữ Hán. -->
              {#if g.han_viet.length && g.han_viet_origin !== 'ai'}
                <strong class="hv">{g.han_viet.join(', ')}</strong>
              {/if}
              {#if g.meaning}<span class="mean">{g.meaning}{#if g.meaning_en}<span class="en" title="Nghĩa tiếng Anh của KANJIDIC2, đang chờ soạn tiếng Việt">EN</span>{/if}</span>{/if}
              {#if g.han_viet.length && g.han_viet_origin === 'manual'}<OriginBadge origin="manual" />{/if}
            </span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="parts">
    <span class="muted small">Bản đồ thành phần</span>
    <span class="chips">
      {#each ['木', '亻', '口', '氵'] as part (part)}
        <a class="chip ja" href={href('component', part)}>{part}</a>
      {/each}
    </span>
  </div>
</section>


<style>
  /* ---- Hàng chữ Hán: nhẹ, không cạnh tranh với kế hoạch ---- */
  .kanji-zone {
  }
  .kz-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px 24px;
    margin-bottom: 12px;
  }
  .kz-head h2 {
    margin: 0;
    font-size: var(--fs-md);
    color: var(--muted);
  }
  .kz-head p {
    margin: 2px 0 0;
  }
  .lookup {
    display: flex;
    gap: 8px;
    width: 100%;
    max-width: 340px;
  }
  .lookup input {
    flex: 1;
    min-width: 0;
    font-size: 1.1rem;
  }
  .tiles {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  /* Dưới 1024px chỉ hiện 4 ô để lưới đều hàng. */
  .tiles > li:nth-child(5) {
    display: none;
  }
  .tile-sk {
    height: 64px;
    border-radius: var(--radius-sm);
  }
  a.tile {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: transparent;
    color: inherit;
    text-decoration: none;
    transition:
      background-color var(--dur-fast),
      border-color var(--dur-fast);
  }
  a.tile:active {
    background: var(--card);
  }
  @media (hover: hover) {
    a.tile:hover {
      background: var(--card);
      border-color: var(--line-strong);
    }
  }
  .kanji {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 12px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: 1.6rem;
  }
  .tile-text {
    min-width: 0;
    display: grid;
    line-height: 1.3;
    overflow: hidden;
  }
  /* Nghĩa dài (nhiều nghĩa, tiếng Anh) tối đa hai dòng, không tràn ô trên điện thoại. */
  .mean {
    font-weight: 600;
    overflow-wrap: anywhere;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
  }
  .en {
    display: inline-block;
    margin-left: 6px;
    padding: 0 4px;
    border-radius: 4px;
    font-size: 0.7rem;
    font-weight: 600;
    color: var(--faint);
    border: 1px solid var(--line);
    vertical-align: 1px;
  }
  .hv {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hv {
    color: var(--theme);
    text-transform: uppercase;
    font-size: var(--fs-sm);
  }
  .parts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin-top: 14px;
  }
  .parts .chip {
    min-width: 40px;
    min-height: 40px;
    font-size: 1.15rem;
    background: transparent;
  }

  @media (min-width: 1024px) {
    .tiles {
      grid-template-columns: repeat(5, minmax(0, 1fr));
    }
    .tiles > li:nth-child(5) {
      display: block;
    }
  }
</style>
