<script>
  /**
   * Bộ chọn dạng phân đoạn (cấp N5–N1, kiểu nhập...): một ô trắng trượt tới lựa chọn đang chọn.
   * options: [{ value, label, sub? }] (sub: dòng nhỏ phía dưới, ví dụ số mục). Các ô rộng bằng nhau.
   * `onchange(value)`; mũi tên trái/phải đổi lựa chọn khi đang focus.
   */
  let { options, value, onchange = () => {}, label = '', disabled = false, minItem = 88 } = $props();

  const idx = $derived(Math.max(0, options.findIndex((o) => o.value === value)));
  let els = [];

  function key(e, i) {
    if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
    e.preventDefault();
    const next = (i + (e.key === 'ArrowRight' ? 1 : -1) + options.length) % options.length;
    onchange(options[next].value);
    els[next]?.focus();
  }
</script>

<div
  class="seg"
  role="radiogroup"
  aria-label={label}
  style="--n: {options.length}; --w: {1 / options.length}; --i: {idx}; --min: {minItem}px"
>
  <span class="thumb" aria-hidden="true"></span>
  {#each options as o, i (o.value)}
    <button
      bind:this={els[i]}
      type="button"
      role="radio"
      aria-checked={i === idx}
      tabindex={i === idx ? 0 : -1}
      {disabled}
      class:two={o.sub !== undefined}
      onclick={() => onchange(o.value)}
      onkeydown={(e) => key(e, i)}
    >
      <span class="lab">{o.label}</span>
      {#if o.sub !== undefined}<span class="sub">{o.sub}</span>{/if}
    </button>
  {/each}
</div>

<style>
  .seg {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--n), 1fr);
    width: min(100%, calc(var(--n) * var(--min)));
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: 14px;
    background: color-mix(in srgb, var(--theme) 7%, #fff);
  }
  /* Ô trắng trượt: mọi ô rộng bằng nhau nên chỉ cần dịch theo chỉ số. */
  .thumb {
    position: absolute;
    top: 4px;
    bottom: 4px;
    left: 4px;
    /* Nhân với --w (= 1/n) thay vì chia cho --n: chia cho biến số trả về 0 ở một số bản Chrome, ô trắng biến mất. */
    width: calc((100% - 8px) * var(--w));
    border-radius: 10px;
    background: var(--card);
    box-shadow: var(--shadow);
    transform: translateX(calc(var(--i) * 100%));
    transition: transform var(--dur) var(--ease-out);
  }
  button {
    position: relative;
    display: grid;
    align-content: center;
    justify-items: center;
    min-height: 44px;
    padding: 4px 2px;
    white-space: nowrap;
    border: 0;
    border-radius: 10px;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 650;
    line-height: 1.2;
    cursor: pointer;
    touch-action: manipulation;
    transition: color var(--dur-fast);
  }
  button.two {
    min-height: 52px;
  }
  button[aria-checked='true'] {
    color: var(--theme-ink);
  }
  button:disabled {
    cursor: default;
  }
  .sub {
    font-size: var(--fs-xs);
    font-weight: 500;
    color: var(--faint);
    font-variant-numeric: tabular-nums;
  }
  button[aria-checked='true'] .sub {
    color: var(--theme);
  }
  @media (hover: hover) {
    button:not(:disabled):not([aria-checked='true']):hover {
      color: var(--text);
    }
  }
</style>
