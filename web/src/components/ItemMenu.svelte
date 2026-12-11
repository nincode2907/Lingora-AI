<script>
  /**
   * Menu ba chấm của câu đang học: «Đã biết», «Bỏ từ này», «Sửa nghĩa». Các thao tác này hiếm dùng nên
   * gom vào một nút nhỏ, không chiếm chỗ dưới nút chấm (đợt 2 của docs/coach-plan.md).
   *
   * Props: dropLabel (chữ của «Bỏ …»), canEdit (hiện «Sửa nghĩa»), disabled, onknown, ondrop, onedit.
   */
  let { dropLabel = 'Bỏ mục này', canEdit = false, disabled = false, onknown, ondrop, onedit } = $props();

  let open = $state(false);
  let root = $state(null);

  function pick(fn) {
    open = false;
    fn?.();
  }

  function onDocClick(e) {
    if (open && root && !root.contains(e.target)) open = false;
  }

  function onKey(e) {
    if (open && e.key === 'Escape') {
      e.stopPropagation();
      open = false;
      root?.querySelector('button')?.focus();
    }
  }

  $effect(() => {
    if (open) root?.querySelector('[role="menuitem"]')?.focus({ preventScroll: true });
  });
</script>

<svelte:document onclick={onDocClick} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="item-menu" bind:this={root} onkeydown={onKey}>
  <button
    type="button"
    class="trigger"
    aria-label="Thao tác với mục này"
    aria-haspopup="menu"
    aria-expanded={open}
    {disabled}
    onclick={() => (open = !open)}
  >
    <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
      <circle cx="5" cy="12" r="1.8" /><circle cx="12" cy="12" r="1.8" /><circle cx="19" cy="12" r="1.8" />
    </svg>
  </button>
  {#if open}
    <div class="menu" role="menu">
      <button type="button" role="menuitem" onclick={() => pick(onknown)}>Đã biết</button>
      {#if canEdit}
        <button type="button" role="menuitem" onclick={() => pick(onedit)}>Sửa nghĩa</button>
      {/if}
      <button type="button" role="menuitem" class="drop" onclick={() => pick(ondrop)}>{dropLabel}</button>
    </div>
  {/if}
</div>

<style>
  .item-menu {
    position: relative;
  }
  .trigger {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 40px;
    height: 40px;
    border: 1px solid transparent;
    border-radius: 12px;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    touch-action: manipulation;
  }
  .trigger svg {
    fill: currentColor;
  }
  .trigger[aria-expanded='true'],
  .trigger:not(:disabled):hover {
    background: var(--surface-2);
    border-color: var(--line);
  }
  .trigger:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .menu {
    position: absolute;
    right: 0;
    top: calc(100% + 4px);
    z-index: 5;
    min-width: 180px;
    display: grid;
    padding: 6px;
    border: 1px solid var(--line);
    border-radius: 14px;
    background: var(--card);
    box-shadow: var(--shadow);
    animation: lg-rise var(--dur-fast) var(--ease-out) backwards;
  }
  .menu button {
    min-height: 44px;
    padding: 0 12px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .menu button:hover,
  .menu button:focus-visible {
    background: var(--theme-soft);
  }
  .menu button.drop {
    color: var(--danger);
  }
  .menu button.drop:hover,
  .menu button.drop:focus-visible {
    background: var(--danger-soft);
  }
</style>
