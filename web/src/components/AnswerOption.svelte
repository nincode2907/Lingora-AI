<script>
  /**
   * Một phương án trong câu chọn đáp án (chọn nghĩa, bài ngữ pháp, đọc hiểu). Bên trái là vòng tròn
   * trạng thái: trống → chấm (đang chọn) → dấu kiểm (đúng) → dấu gạch (sai). Đúng thì phồng lên,
   * sai thì lắc; phương án không liên quan mờ đi để mắt dừng ở kết quả.
   *
   * Props: selected (đang chọn, chưa chấm), right, wrong, dim (mờ đi), eliminated (đã loại bằng
   * gợi ý: gạch ngang, không chọn được), disabled, ja (chữ Nhật), hotkey (phím tắt chọn phương án,
   * hiện ở góc phải trên máy có chuột và bàn phím), onclick, children.
   */
  let {
    selected = false,
    right = false,
    wrong = false,
    dim = false,
    eliminated = false,
    disabled = false,
    ja = false,
    hotkey = '',
    onclick,
    children,
  } = $props();
</script>

<button
  type="button"
  class="option"
  class:ja
  class:selected
  class:right
  class:wrong
  class:dim
  class:eliminated
  disabled={disabled || eliminated}
  {onclick}
  aria-pressed={selected || undefined}
>
  <span class="mark" aria-hidden="true">
    {#if right}
      <svg viewBox="0 0 16 16" width="14" height="14"><path d="M3.5 8.5l3 3 6-7" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" /></svg>
    {:else if wrong}
      <svg viewBox="0 0 16 16" width="14" height="14"><path d="M4.5 4.5l7 7M11.5 4.5l-7 7" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" /></svg>
    {:else if selected}
      <span class="dot"></span>
    {/if}
  </span>
  <span class="text">{@render children?.()}</span>
  {#if hotkey && !eliminated}<kbd class="hk" aria-hidden="true">{hotkey}</kbd>{/if}
  {#if right}<span class="sr-only">(đáp án đúng)</span>{/if}
  {#if wrong}<span class="sr-only">(sếp đã chọn, chưa đúng)</span>{/if}
  {#if eliminated}<span class="sr-only">(đã loại bằng gợi ý)</span>{/if}
</button>

<style>
  .option {
    display: flex;
    align-items: center;
    gap: 12px;
    width: 100%;
    min-height: 52px;
    padding: 10px 14px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--card);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    touch-action: manipulation;
    transition:
      transform var(--dur-fast) var(--ease),
      background-color var(--dur-fast),
      border-color var(--dur-fast),
      opacity var(--dur) var(--ease),
      box-shadow var(--dur) var(--ease);
  }
  .option.ja {
    font-size: 1.15rem;
  }
  .text {
    flex: 1;
    min-width: 0;
    line-height: 1.35;
  }
  .mark {
    flex: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    border: 2px solid var(--line-strong);
    color: #fff;
    transition:
      background-color var(--dur-fast),
      border-color var(--dur-fast);
  }
  .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--theme);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  .option:not(:disabled):active {
    transform: scale(0.985);
  }
  @media (hover: hover) {
    .option:not(:disabled):hover {
      border-color: var(--theme);
      background: var(--theme-soft);
    }
  }
  .option.selected {
    border-color: var(--theme);
    background: var(--theme-soft);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--theme) 16%, transparent);
  }
  .option.selected .mark {
    border-color: var(--theme);
  }

  .option:disabled {
    cursor: default;
  }
  .option.dim {
    opacity: 0.55;
  }
  .option.eliminated {
    opacity: 0.45;
    text-decoration: line-through;
    background: var(--surface-2);
  }
  /* Phím tắt: chỉ hiện trên máy có chuột và bàn phím (điện thoại không có bàn phím số). */
  .hk {
    display: none;
    flex: none;
    min-width: 1.7em;
    padding: 0 6px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    border-radius: 6px;
    color: var(--muted);
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 1.5;
    text-align: center;
  }
  @media (hover: hover) and (pointer: fine) and (min-width: 768px) {
    .hk {
      display: inline-block;
    }
  }
  .option.right {
    border-color: var(--theme);
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-weight: 600;
    animation: lg-pop var(--dur-slow) var(--ease-spring);
  }
  .option.right .mark {
    background: var(--theme);
    border-color: var(--theme);
    animation: lg-scale-in var(--dur) var(--ease-spring) backwards;
  }
  .option.wrong {
    border-color: var(--danger);
    background: var(--danger-soft);
    color: var(--danger);
    animation: lg-shake var(--dur-slow) var(--ease);
  }
  .option.wrong .mark {
    background: var(--danger);
    border-color: var(--danger);
  }
</style>
