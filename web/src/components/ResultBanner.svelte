<script>
  /**
   * Kết quả một câu: dải màu có biểu tượng (dấu kiểm xanh hoặc dấu gạch đỏ), hiện lên bằng hiệu
   * ứng rise. Mặc định chỉ một dòng gọn («Đúng rồi.», «Chưa đúng.»). Câu không có phương án để tô
   * (gõ, điền, sắp xếp, ghép cặp) thì truyền đáp án làm children: hiện đúng một lần, nổi bật bên dưới.
   *
   * Props: ok (đúng hay sai), title (dòng chính), children (đáp án / ghi chú, tuỳ chọn).
   */
  let { ok = false, title = '', children } = $props();
</script>

<div class="result" class:ok class:bad={!ok} role="status">
  <span class="icon" aria-hidden="true">
    {#if ok}
      <svg viewBox="0 0 16 16" width="16" height="16"><path d="M3.5 8.5l3 3 6-7" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" /></svg>
    {:else}
      <svg viewBox="0 0 16 16" width="16" height="16"><path d="M4.5 4.5l7 7M11.5 4.5l-7 7" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" /></svg>
    {/if}
  </span>
  <div class="body">
    <strong>{title}</strong>
    {#if children}<div class="detail">{@render children()}</div>{/if}
  </div>
</div>

<style>
  .result {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 9px 14px;
    border-radius: var(--radius-sm);
    animation: lg-rise var(--dur) var(--ease-out) backwards;
  }
  .result.ok {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .result.bad {
    background: var(--danger-soft);
    color: var(--danger);
  }
  .icon {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    color: #fff;
    animation: lg-scale-in var(--dur) var(--ease-spring) 80ms backwards;
  }
  .ok .icon {
    background: var(--theme);
  }
  .bad .icon {
    background: var(--danger);
  }
  .body {
    min-width: 0;
    display: grid;
    gap: 2px;
    padding-top: 2px;
  }
  .body strong {
    font-size: var(--fs-md);
    line-height: 26px;
  }
  .detail:empty {
    display: none;
  }
  .detail {
    color: var(--text);
    font-size: var(--fs-xl);
    font-weight: 650;
    line-height: 1.35;
    padding-bottom: 2px;
    overflow-wrap: anywhere;
  }
</style>
