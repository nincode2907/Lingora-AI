<script>
  /**
   * Một chữ có chú thích (từ hỗ trợ sếp chưa học): gạch chân chấm; rê chuột (máy tính) hoặc nhấn giữ
   * (điện thoại) thì hiện cách đọc và nghĩa ngay trên chữ. Nhấn giữ không tính là chạm vào mảnh câu
   * chứa chữ (bài sắp xếp, sửa câu sai).
   *
   * Props: gloss ({ text, reading, meaning, note } của `supportLines`), children (chữ, có thể có ruby).
   */
  let { gloss, children } = $props();

  const HOLD_MS = 450;
  let open = $state(false);
  let held = false;
  let timer = null;
  let el = $state(null);
  let pop = $state(null);
  // Lệch ngang của ô chú thích để không tràn mép màn hình (chữ ở sát mép trái hay phải).
  let dx = $state(0);
  const EDGE = 8;

  $effect(() => {
    if (!open || !pop) {
      dx = 0;
      return;
    }
    dx = 0;
    const r = pop.getBoundingClientRect();
    const w = document.documentElement.clientWidth;
    if (r.left < EDGE) dx = EDGE - r.left;
    else if (r.right > w - EDGE) dx = w - EDGE - r.right;
  });

  function down(e) {
    if (e.pointerType === 'mouse') return;
    held = false;
    clearTimeout(timer);
    timer = setTimeout(() => {
      held = true;
      open = true;
    }, HOLD_MS);
  }
  function cancel() {
    clearTimeout(timer);
  }
  function enter(e) {
    if (e.pointerType === 'mouse') open = true;
  }
  function leave(e) {
    if (e.pointerType === 'mouse') open = false;
  }
  // Nhấn giữ vừa mở chú thích: không để lần thả tay thành lần chạm vào mảnh câu.
  function click(e) {
    if (held) {
      held = false;
      e.preventDefault();
      e.stopPropagation();
    }
  }
  function outside(e) {
    if (open && el && !el.contains(e.target)) open = false;
  }
</script>

<svelte:window onpointerdown={outside} />

<span
  class="gloss"
  class:open
  bind:this={el}
  onpointerdown={down}
  onpointerup={cancel}
  onpointercancel={cancel}
  onpointermove={(e) => e.pointerType !== 'mouse' && Math.abs(e.movementX) + Math.abs(e.movementY) > 6 && cancel()}
  onpointerenter={enter}
  onpointerleave={leave}
  onclick={click}
  oncontextmenu={(e) => e.preventDefault()}
  onfocus={() => (open = true)}
  onblur={() => (open = false)}
  aria-label="{gloss.text}{gloss.reading ? `, đọc ${gloss.reading}` : ''}{gloss.meaning ? `: ${gloss.meaning}` : ''}"
  role="note"
>{@render children()}{#if open}<span class="pop" role="tooltip" bind:this={pop} style="--dx: {dx}px"><span class="ja"
        >{gloss.text}{#if gloss.reading}（{gloss.reading}）{/if}</span
      >{#if gloss.meaning}<span class="m">{gloss.meaning}</span>{/if}{#if gloss.note}<span class="n">{gloss.note}</span>{/if}</span
    >{/if}</span>

<style>
  .gloss {
    position: relative;
    text-decoration: underline dotted var(--warn, #c98a1b);
    text-decoration-thickness: 2px;
    text-underline-offset: 0.22em;
    -webkit-touch-callout: none;
    -webkit-user-select: none;
    user-select: none;
    cursor: help;
  }
  .pop {
    position: absolute;
    bottom: calc(100% + 6px);
    left: 50%;
    transform: translateX(calc(-50% + var(--dx, 0px)));
    z-index: 20;
    display: grid;
    gap: 2px;
    width: max-content;
    max-width: 220px;
    padding: 6px 10px;
    border-radius: var(--radius-sm, 8px);
    background: var(--text, #1d2b24);
    color: var(--surface, #fff);
    font-size: 0.8rem;
    font-weight: 400;
    line-height: 1.35;
    text-align: left;
    white-space: normal;
    box-shadow: 0 4px 14px rgb(0 0 0 / 0.18);
    pointer-events: none;
  }
  .pop::after {
    content: '';
    position: absolute;
    top: 100%;
    left: 50%;
    /* Mũi tên vẫn chỉ vào chữ khi ô bị đẩy vào trong màn hình. */
    transform: translateX(calc(-50% - var(--dx, 0px)));
    border: 5px solid transparent;
    border-top-color: var(--text, #1d2b24);
  }
  .pop .ja {
    font-weight: 600;
  }
  .pop .n {
    opacity: 0.7;
    font-size: 0.72rem;
  }
</style>
