<script>
  /**
   * Đầu lượt học: tên lượt, số đếm và thanh tiến độ mảnh (làm tới đâu, tô tới đó).
   * Props: label, count (chữ bên phải), done, total.
   */
  let { label, count = '', done = 0, total = 0 } = $props();

  const p = $derived(total > 0 ? Math.min(1, Math.max(0, done / total)) : 0);
</script>

<div class="head">
  <div class="row between">
    <span class="eyebrow">{label}</span>
    <span class="count small muted">{count}</span>
  </div>
  <div
    class="progress"
    style="--p: {p}"
    role="progressbar"
    aria-label={label}
    aria-valuemin="0"
    aria-valuemax={total}
    aria-valuenow={done}
  ></div>
</div>

<style>
  .head {
    display: grid;
    gap: 6px;
    margin-bottom: 14px;
  }
  .head .eyebrow {
    margin: 0;
  }
  .count {
    font-variant-numeric: tabular-nums;
  }
  .progress {
    height: 6px;
  }
</style>
