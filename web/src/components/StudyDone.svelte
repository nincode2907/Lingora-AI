<script>
  /**
   * Thẻ tổng kết cuối lượt: dấu kiểm vẽ ra nhẹ (không pháo giấy), tiêu đề, phần thân tuỳ màn
   * (children) và các hành động tiếp theo (actions).
   */
  let { title, children, actions } = $props();
</script>

<section class="card raised done">
  <div class="check" aria-hidden="true">
    <svg viewBox="0 0 48 48" width="48" height="48">
      <path d="M13 25.5l8 8 15-17" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round" stroke-linejoin="round" pathLength="1" />
    </svg>
  </div>
  <h1 class="reveal" style="--i: 1">{title}</h1>
  <div class="body reveal" style="--i: 2">{@render children?.()}</div>
  <div class="actions-col reveal" style="--i: 3">{@render actions?.()}</div>
</section>

<style>
  .done {
    display: grid;
    justify-items: center;
    gap: 14px;
    padding: 32px 20px 24px;
    text-align: center;
  }
  @media (min-width: 768px) {
    .done {
      padding: 44px 40px 32px;
    }
  }
  .check {
    display: grid;
    place-items: center;
    width: 84px;
    height: 84px;
    border-radius: 50%;
    background: var(--theme-soft);
    color: var(--theme);
    animation: lg-scale-in var(--dur-slow) var(--ease-spring) backwards;
  }
  .check path {
    stroke-dasharray: 1;
    animation: draw var(--dur-slow) var(--ease-out) 220ms backwards;
  }
  @keyframes draw {
    from {
      stroke-dashoffset: 1;
    }
  }
  h1 {
    margin: 0;
    font-size: var(--fs-xl);
  }
  .body {
    display: grid;
    gap: 8px;
    width: 100%;
    justify-items: center;
  }
  .body :global(p) {
    margin: 0;
  }
  .actions-col {
    display: grid;
    gap: 8px;
    width: 100%;
    max-width: 360px;
    margin-top: 6px;
  }
</style>
