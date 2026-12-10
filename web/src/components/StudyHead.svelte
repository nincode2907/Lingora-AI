<script>
  /**
   * Đầu lượt học (chế độ tập trung: điện thoại không có thanh tab): nút ✕ «Thoát» về màn hình chính,
   * thanh tiến độ mảnh (làm tới đâu, tô tới đó) và số đếm «8/27». Không có gì khác.
   * Tên lượt chỉ hiện trên màn rộng (có thanh điều hướng) và làm nhãn đọc cho thanh tiến độ.
   * Props: label, count (chữ bên phải, ví dụ «8/27»), done, total, exitHref (mặc định #/), methods
   * (hai chip phương pháp «ôn ngắt quãng», «nhớ chủ động» dẫn tới màn Phương pháp học; chỉ hiện từ
   * 768px trở lên, rất nhỏ và nhạt).
   */
  import { methodById } from '../science.js';

  let { label = '', count = '', done = 0, total = 0, exitHref = '#/', methods = false } = $props();
  // Tên lấy từ science.js để khớp màn «Phương pháp học»; giữ dạng chữ nhỏ, nhạt cho đầu lượt học.
  const methodLinks = ['spaced-repetition', 'active-recall'].map(methodById).filter(Boolean);

  const p = $derived(total > 0 ? Math.min(1, Math.max(0, done / total)) : 0);
</script>

<div class="head">
  <a class="exit" href={exitHref} aria-label="Thoát lượt này về màn hình chính">
    <svg viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M3.5 3.5l9 9M12.5 3.5l-9 9" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" /></svg>
    Thoát
  </a>
  {#if label}<span class="eyebrow label">{label}</span>{/if}
  {#if methods}
    <span class="methods">
      {#each methodLinks as m (m.id)}
        <a class="method-chip" href="#/science#{m.id}">{m.name}</a>
      {/each}
    </span>
  {/if}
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

<style>
  .methods {
    display: none;
  }
  @media (min-width: 768px) {
    .methods {
      display: inline-flex;
      gap: 6px;
    }
  }
  .method-chip {
    padding: 1px 9px;
    border: 1px solid var(--line);
    border-radius: 999px;
    color: var(--faint);
    font-size: var(--fs-xs);
    font-weight: 500;
    line-height: 1.6;
    text-decoration: none;
    white-space: nowrap;
  }
  @media (hover: hover) {
    .method-chip:hover {
      border-color: var(--theme);
      color: var(--theme-ink);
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
