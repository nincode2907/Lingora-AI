<script>
  /**
   * Kết quả một câu: dải màu có biểu tượng (dấu kiểm xanh hoặc dấu gạch đỏ), hiện lên bằng hiệu
   * ứng rise. Đúng: chỉ một dòng. Sai: dòng nhãn «Chưa đúng» rồi đáp án đúng nổi bật bên dưới.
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
    gap: 12px;
    padding: 12px 14px;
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
    width: 28px;
    height: 28px;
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
    padding-top: 3px;
  }
  .detail {
    color: var(--text);
    font-size: var(--fs-lg);
    font-weight: 650;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
</style>
