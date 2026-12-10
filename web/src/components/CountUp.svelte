<script>
  /**
   * Số đếm lên tới giá trị thật (ease-out); đổi giá trị thì đếm từ số đang hiện tới số mới.
   * Máy bật «giảm chuyển động» thì hiện thẳng số cuối. Người dùng đọc màn hình nghe số thật, không nghe từng bước đếm.
   */
  import { untrack } from 'svelte';
  import { countAt } from '../growth-view.js';

  let { value = 0, duration = 900, prefix = '' } = $props();

  let shown = $state(0);
  let raf = 0;
  const reduce = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

  $effect(() => {
    const to = Math.round(Number(value) || 0);
    const from = untrack(() => shown);
    cancelAnimationFrame(raf);
    if (reduce || from === to || typeof requestAnimationFrame !== 'function') {
      shown = to;
      return;
    }
    const t0 = performance.now();
    const step = (now) => {
      const t = (now - t0) / duration;
      shown = countAt(from, to, t);
      if (t < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  });
</script>

<span class="cu"><span aria-hidden="true">{prefix}{shown}</span><span class="sr">{prefix}{Math.round(Number(value) || 0)}</span></span>

<style>
  .cu {
    font-variant-numeric: tabular-nums;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
