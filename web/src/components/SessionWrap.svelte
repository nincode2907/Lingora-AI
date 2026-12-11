<script>
  /**
   * Phần cuối của màn kết thúc (Quick, Ôn tập): các mục cần củng cố của buổi (sai, xem đáp án, đúng nhờ
   * gợi ý; máy chủ tính từ nhật ký) và nhận xét của Lingora Coach cho buổi này khi việc nền đã xong
   * (mẫu 6). Không gọi AI: chỉ đọc nhận định đã lưu, hỏi lại vài lần trong lúc việc nền còn chạy.
   *
   * Props:
   *  - weak: danh sách mục (WeakItem của máy chủ), hoặc null khi chưa có;
   *  - since: thời điểm buổi bắt đầu (ISO), để chỉ lấy nhận xét của buổi này.
   */
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { href } from '../router.js';
  import brand from '../../../assets/brand/brand.json';
  import OriginBadge from './OriginBadge.svelte';
  import { sessionInsight, COACH_POLL_TRIES, COACH_POLL_MS } from '../study-extras.js';

  let { weak = null, since = '' } = $props();

  let insight = $state(null);

  const linkOf = (w) =>
    w.kind === 'kanji' ? href('kanji', w.text) : w.kind === 'grammar' ? href('grammar', String(w.item_id)) : null;

  onMount(() => {
    let tries = 0;
    let timer = null;
    let alive = true;
    async function look() {
      tries += 1;
      try {
        insight = sessionInsight(await api.coachInsights(5), since);
      } catch {
        // Không lấy được nhận xét thì thôi; phần còn lại của màn kết thúc vẫn đủ.
      }
      if (alive && !insight && tries < COACH_POLL_TRIES) timer = setTimeout(look, COACH_POLL_MS);
    }
    if (since) look();
    return () => {
      alive = false;
      clearTimeout(timer);
    };
  });
</script>

{#if weak?.length}
  <div class="wrap-block weak" data-testid="session-weak">
    <h2 class="small">Cần củng cố tiếp ({weak.length})</h2>
    <ul>
      {#each weak as w (w.item_id + ':' + w.skill)}
        {@const link = linkOf(w)}
        <li>
          {#if link}
            <a class="ja text" href={link}>{w.text}</a>
          {:else}
            <span class="ja text">{w.text}</span>
          {/if}
          {#if w.reading && w.reading !== w.text}<span class="ja muted small">{w.reading}</span>{/if}
          {#if w.meaning}<span class="small">{w.meaning}</span>{/if}
          <span class="note muted small">{w.note}</span>
        </li>
      {/each}
    </ul>
    <p class="muted small">Các mục này sẽ quay lại sớm hơn trong lượt ôn.</p>
  </div>
{/if}

{#if insight}
  <div class="wrap-block coach reveal" data-testid="session-coach">
    <div class="head">
      <strong class="small">{brand.features.coach}</strong>
      <OriginBadge origin="ai" />
    </div>
    <p>{insight.text}</p>
  </div>
{/if}

<style>
  .wrap-block {
    width: 100%;
    display: grid;
    gap: 8px;
    text-align: left;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  h2 {
    margin: 0;
    font-weight: 650;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 8px;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
  }
  .text {
    font-size: var(--fs-lg);
    font-weight: 650;
  }
  .note {
    flex-basis: 100%;
  }
  p {
    margin: 0;
  }
  .coach .head {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .coach {
    background: var(--theme-soft);
    border-color: color-mix(in srgb, var(--theme) 22%, transparent);
  }
</style>
