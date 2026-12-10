<script>
  /**
   * Nguồn của một nội dung: `source` (dữ liệu gốc), `ai` (Lingora Coach soạn), `manual` (sếp sửa).
   * `aiLabel` đổi chữ cho chỗ AI điền (ví dụ «AI điền» cho âm Hán Việt).
   * Nhãn «AI» luôn hiện rõ (màu hổ phách) để sếp biết chỗ nào có thể sai và sửa được.
   */
  import brand from '../../../assets/brand/brand.json';

  let { origin, aiLabel = '', sourceLabel = '' } = $props();

  const text = $derived(
    origin === 'ai'
      ? aiLabel || `${brand.features.coach} soạn`
      : origin === 'manual'
        ? 'Sếp sửa'
        : origin === 'source'
          ? sourceLabel
          : '',
  );
</script>

{#if text}
  <span class="origin {origin}" title={origin === 'ai' ? 'Do AI soạn, có thể sai: sửa được' : ''}>
    <i class="dot" aria-hidden="true"></i>{text}
  </span>
{/if}

<style>
  .origin {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 1px 9px 1px 7px;
    border-radius: 999px;
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 1.5;
    letter-spacing: 0;
    text-transform: none;
    vertical-align: middle;
    white-space: nowrap;
    border: 1px solid transparent;
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
    opacity: 0.8;
  }
  .origin.ai {
    background: var(--warn-soft);
    color: var(--warn);
    border-color: color-mix(in srgb, var(--warn) 18%, transparent);
  }
  .origin.manual {
    background: var(--theme-soft);
    color: var(--theme-ink);
    border-color: color-mix(in srgb, var(--theme) 16%, transparent);
  }
  .origin.source {
    background: var(--surface-2);
    color: var(--muted);
    border-color: var(--line);
  }
</style>
