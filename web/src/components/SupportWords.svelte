<script>
  /**
   * Từ hỗ trợ sếp chưa học trong câu (Knowledge-aware Content, nhanxet 14/12/2026): cách đọc và nghĩa
   * lấy từ kho, hiện ngay dưới câu để sếp không phải tra từ điển. Từ hỗ trợ không thành thẻ ôn.
   *
   * Props: words (mảng SupportWord của máy chủ).
   */
  import { supportLines } from '../sentence-ruby.js';

  let { words = [] } = $props();
  const lines = $derived(supportLines(words));
</script>

{#if lines.length}
  <div class="support" data-testid="support-words">
    <p class="label small muted"><span class="dot" aria-hidden="true"></span>Từ hỗ trợ chưa học <span class="faint">· không thành thẻ ôn</span></p>
    <ul>
      {#each lines as l, i (i)}
        <li class="small">
          <span class="ja w">{l.text}</span>{#if l.reading}<span class="ja muted">（{l.reading}）</span>{/if}{#if l.meaning}<span> · {l.meaning}</span>{/if}{#if l.note}<span class="faint"> ({l.note})</span>{/if}
        </li>
      {/each}
    </ul>
  </div>
{/if}

<style>
  .support {
    margin-top: 8px;
    padding-top: 8px;
    border-top: 1px dashed var(--line, #ddd);
  }
  .label {
    margin: 0 0 4px;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--warn, #c98a1b);
    flex: none;
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 2px;
  }
  .w {
    font-weight: 600;
    white-space: nowrap;
  }
</style>
