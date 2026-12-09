<script>
  /**
   * Nguồn của một nội dung: `source` (dữ liệu gốc), `ai` (Lingora Coach soạn), `manual` (sếp sửa).
   * `aiLabel` đổi chữ cho chỗ AI điền (ví dụ «AI điền» cho âm Hán Việt).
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
  <span class="origin {origin}" title={origin === 'ai' ? 'Do AI soạn, có thể sai: sửa được' : ''}>{text}</span>
{/if}

<style>
  .origin {
    display: inline-block;
    padding: 1px 7px;
    border-radius: 999px;
    font-size: 0.72rem;
    font-weight: 600;
    vertical-align: middle;
    white-space: nowrap;
  }
  .origin.ai {
    background: #fff4dc;
    color: #8a5a00;
    border: 1px solid #f1d79c;
  }
  .origin.manual {
    background: #e7f6f1;
    color: var(--theme);
    border: 1px solid #b9e3d5;
  }
  .origin.source {
    background: var(--bg);
    color: var(--muted);
    border: 1px solid var(--line);
  }
</style>
