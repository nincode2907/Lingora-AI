<script>
  /**
   * Bản tổng kết kiến thức của buổi (Daily Classroom): mục mới đã học theo loại và câu Coach can thiệp
   * sếp tự làm đúng. Lấy từ sổ ghi của phiên (ReviewSession.log), không gọi AI. Không có gì mới thì
   * không hiện: màn kết thúc không cố tạo lời khen.
   *
   * Props: log ({ learned, fixed }).
   */
  import { knowledgeSummary } from '../lesson-intro.js';
  import { href } from '../router.js';

  let { log } = $props();
  const sum = $derived(knowledgeSummary(log));

  const linkOf = (x) =>
    x.kind === 'kanji' ? href('kanji', x.text) : x.kind === 'grammar' ? href('grammar', String(x.item_id)) : null;
</script>

{#if sum.groups.length}
  <div class="learned" data-testid="session-learned">
    <h2 class="small">Kiến thức mới hôm nay ({sum.total})</h2>
    {#each sum.groups as g (g.kind)}
      <div class="group">
        <p class="eyebrow">{g.label} · {g.items.length}</p>
        <ul>
          {#each g.items as x (x.item_id)}
            {@const link = linkOf(x)}
            <li>
              {#if link}<a class="ja text" href={link}>{x.text}</a>{:else}<span class="ja text">{x.text}</span>{/if}
              {#if x.reading}<span class="ja muted small">{x.reading}</span>{/if}
              {#if x.meaning}<span class="small">{x.meaning}</span>{/if}
            </li>
          {/each}
        </ul>
      </div>
    {/each}
    <p class="muted small">Mới là lần học đầu. Em sẽ kiểm tra lại ở các buổi sau để xem sếp tự nhớ được chưa.</p>
  </div>
{/if}

{#if sum.fixed.length}
  <div class="learned fixed" data-testid="session-fixed">
    <h2 class="small">Tiến bộ quan sát được ({sum.fixed.length})</h2>
    <ul>
      {#each sum.fixed as x (x.item_id)}
        <li>
          <span class="ja text">{x.text}</span>
          {#if x.reading}<span class="ja muted small">{x.reading}</span>{/if}
          <span class="small">Đã tự nhớ lại {x.skill || 'mục này'}, không cần gợi ý</span>
        </li>
      {/each}
    </ul>
    <p class="muted small">Đây là nhớ lại trong buổi. Còn chờ kiểm chứng sau khoảng nghỉ.</p>
  </div>
{/if}

<style>
  .learned {
    width: 100%;
    display: grid;
    gap: 10px;
    text-align: left;
    padding: 12px 14px;
    border: 1px solid color-mix(in srgb, var(--theme) 30%, var(--line));
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
  }
  .learned.fixed {
    background: var(--surface-2);
    border-color: var(--line);
  }
  h2 {
    margin: 0;
    font-weight: 650;
  }
  .group {
    display: grid;
    gap: 6px;
  }
  .eyebrow {
    margin: 0;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 6px;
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
  p {
    margin: 0;
  }
</style>
