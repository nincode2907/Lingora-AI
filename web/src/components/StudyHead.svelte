<script>
  /**
   * Đầu lượt học (chế độ tập trung: điện thoại không có thanh tab): nút ✕ “Thoát” về màn hình chính,
   * thanh tiến độ mảnh (làm tới đâu, tô tới đó) và số đếm “8/27”. Dưới đó, nếu có `situation`, là một
   * dòng ScienceIndicator rất nhỏ nói lượt này đang dùng phương pháp học nào.
   * Tên lượt chỉ hiện trên màn rộng (có thanh điều hướng) và làm nhãn đọc cho thanh tiến độ.
   * Props: label, count (chữ bên phải, ví dụ “8/27”), done, total, exitHref (mặc định #/), situation
   * ("review" hoặc "quick": chọn các phương pháp app thật sự dùng ở lượt đó; bỏ trống thì không hiện).
   */
  import ScienceIndicator from './ScienceIndicator.svelte';

  let { label = '', count = '', done = 0, total = 0, exitHref = '#/', situation = '' } = $props();
  // Ôn tập: lịch ôn FSRS và hỏi trước khi cho xem đáp án. Buổi 5 phút: gói ngắn, vẫn hỏi trước.
  const METHOD_IDS = {
    review: ['spaced-repetition', 'active-recall'],
    quick: ['five-minute-rule', 'active-recall'],
  };
  const methodIds = $derived(METHOD_IDS[situation] ?? []);

  const p = $derived(total > 0 ? Math.min(1, Math.max(0, done / total)) : 0);
</script>

<div class="head">
  <a class="exit" href={exitHref} aria-label="Thoát lượt này về màn hình chính">
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M3.5 3.5l9 9M12.5 3.5l-9 9" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" /></svg>
    Thoát
  </a>
  {#if label}<span class="eyebrow label">{label}</span>{/if}
  <div
    class="progress"
    style="--p: {p}"
    role="progressbar"
    aria-label={label || 'Tiến độ'}
    aria-valuemin="0"
    aria-valuemax={total}
    aria-valuenow={done}
  ></div>
  <span class="count muted">{count}</span>
</div>
<div class="science">
  {#if methodIds.length}<ScienceIndicator ids={methodIds} {situation} />{/if}
  <!-- Chế độ tập trung ẩn thanh trên đầu, nên lối hỏi Coach nằm ở đây (App.svelte nghe sự kiện). -->
  <button type="button" class="ask" onclick={() => window.dispatchEvent(new CustomEvent('lingora:coach'))}>Hỏi Coach</button>
</div>

<style>
  /* Chừa chỗ để vùng chạm 44px của dòng khoa học không đè lên vùng chạm của nút Thoát phía trên. */
  .science {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    margin: 10px 0 4px;
  }
  .ask {
    flex: none;
    margin-left: auto;
    min-height: 44px;
    padding: 0 4px 0 12px;
    border: 0;
    background: none;
    color: var(--theme-ink);
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 650;
    touch-action: manipulation;
  }
  .ask:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
    border-radius: 8px;
  }
  /* Màn rộng đã có nút Coach ở thanh trên đầu. */
  @media (min-width: 768px) {
    .ask {
      display: none;
    }
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 8px;
  }
  /* Vùng chạm cao 44px, lề âm để không làm đầu trang cao thêm. */
  .exit {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 44px;
    margin: -6px 0 -6px -10px;
    padding: 0 12px 0 10px;
    border-radius: 10px;
    color: var(--muted);
    font-size: var(--fs-sm);
    font-weight: 600;
    text-decoration: none;
    touch-action: manipulation;
  }
  .exit:active {
    background: var(--theme-soft);
  }
  @media (hover: hover) {
    .exit:hover {
      background: var(--theme-soft);
      color: var(--theme-ink);
    }
  }
  .label {
    display: none;
    margin: 0;
    white-space: nowrap;
  }
  @media (min-width: 768px) {
    .label {
      display: block;
    }
  }
  .progress {
    flex: 1;
    min-width: 0;
    height: 6px;
  }
  .count {
    flex: none;
    font-size: var(--fs-sm);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    min-width: 3.2ch;
    text-align: right;
  }
</style>
