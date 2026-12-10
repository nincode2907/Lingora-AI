<script>
  /**
   * Một trường sửa tay được ngay tại chỗ. Lưu thì máy chủ ghi bản «bạn sửa»; AI soạn lại cũng không
   * ghi đè bản này.
   *
   * Props: itemId, field, value (chuỗi, hoặc mảng chuỗi khi `list`), origin, label, placeholder,
   * multiline, aiLabel, sourceLabel, ja, quiet (không hiện nhãn nguồn: thẻ tự có một dòng «do Lingora
   * Coach soạn» chung, xem AiNote), onsaved(newValue, itemId lúc bấm lưu).
   */
  import { api } from '../api.js';
  import OriginBadge from './OriginBadge.svelte';

  let {
    itemId,
    field,
    value = null,
    origin = '',
    label = '',
    placeholder = 'Chưa có',
    list = false,
    multiline = false,
    aiLabel = '',
    sourceLabel = '',
    ja = false,
    quiet = false,
    onsaved = () => {},
  } = $props();

  let editing = $state(false);
  let draft = $state('');
  let busy = $state(false);
  let error = $state('');
  // Giá trị đang hiện (cập nhật ngay sau khi lưu, không chờ tải lại cả màn hình).
  let shown = $state(null);
  let shownOrigin = $state('');

  $effect(() => {
    shown = value;
    shownOrigin = origin;
  });

  const display = $derived(
    list ? (Array.isArray(shown) ? shown.join('; ') : '') : typeof shown === 'string' ? shown : '',
  );

  function start(e) {
    e?.stopPropagation();
    draft = display;
    error = '';
    editing = true;
  }

  async function save(e) {
    e?.preventDefault();
    e?.stopPropagation();
    busy = true;
    error = '';
    // Gắn kết quả với từ đã sửa: bạn có thể đã sang thẻ khác khi máy chủ lưu xong.
    const savedItemId = itemId;
    try {
      const out = await api.editField(savedItemId, field, draft);
      shown = list ? JSON.parse(out.value) : out.value;
      shownOrigin = 'manual';
      editing = false;
      onsaved(shown, savedItemId);
    } catch (err) {
      error = err.message;
    } finally {
      busy = false;
    }
  }

  function cancel(e) {
    e?.stopPropagation();
    editing = false;
    error = '';
  }

  // Mở ô sửa thì đưa con trỏ vào ô, cuối chữ.
  function focusEnd(node) {
    node.focus();
    const n = node.value.length;
    node.setSelectionRange?.(n, n);
  }

  // Esc huỷ; Ctrl/Cmd+Enter lưu (ô nhiều dòng cần Enter để xuống dòng).
  function keydown(e) {
    if (e.key === 'Escape') cancel(e);
    else if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) save(e);
  }
</script>

<div class="field ef">
  {#if label}
    <div class="label">
      <span>{label}</span>
      {#if !quiet}<OriginBadge origin={shownOrigin} {aiLabel} {sourceLabel} />{/if}
    </div>
  {/if}
  {#if editing}
    <form onsubmit={save} onkeydown={keydown}>
      {#if multiline}
        <textarea bind:value={draft} rows="4" class:ja use:focusEnd></textarea>
      {:else}
        <input bind:value={draft} class:ja autocomplete="off" use:focusEnd />
      {/if}
      {#if list}<p class="hint">Nhiều nghĩa thì cách nhau bằng dấu «;».</p>{/if}
      <div class="btns">
        <button class="btn primary sm" type="submit" disabled={busy}>Lưu</button>
        <button class="btn link" type="button" onclick={cancel} disabled={busy}>Huỷ</button>
      </div>
      {#if error}<p class="error small">{error}</p>{/if}
    </form>
  {:else}
    <div class="view">
      <div class="val">
        <span class="value" class:ja class:blank={!display}>{display || placeholder}</span>
        {#if !label && !quiet}<OriginBadge origin={shownOrigin} {aiLabel} {sourceLabel} />{/if}
      </div>
      <button class="edit" type="button" onclick={start} aria-label="Sửa {label || field}">
        <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z" />
        </svg>
        Sửa
      </button>
    </div>
  {/if}
</div>

<style>
  .ef {
    gap: 2px;
  }
  /* Nhãn dùng kiểu chung của .field; chỉ cho badge nguồn nằm cùng hàng. */
  .label {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
  }
  .view {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }
  .val {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
    padding-top: 2px;
  }
  .value {
    white-space: pre-wrap;
    line-height: 1.55;
  }
  .value.blank {
    color: var(--faint);
    font-style: italic;
  }
  /* Nút «Sửa»: nhìn gọn nhưng vùng chạm cao 44px (lấn ra ngoài bằng lề âm). */
  .edit {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-height: 44px;
    margin: -10px -6px -10px 0;
    padding: 0 10px;
    border: none;
    border-radius: 10px;
    background: none;
    color: var(--theme);
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 600;
    cursor: pointer;
    touch-action: manipulation;
    transition:
      background-color var(--dur-fast),
      transform var(--dur-fast) var(--ease);
  }
  .edit:active {
    transform: scale(0.95);
    background: var(--theme-soft);
  }
  @media (hover: hover) {
    .edit:hover {
      background: var(--theme-soft);
    }
  }
  form {
    display: grid;
    gap: 8px;
  }
  textarea {
    resize: vertical;
    line-height: 1.5;
  }
  .hint {
    margin: 0;
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .btns {
    display: flex;
    align-items: center;
    gap: 6px;
  }
</style>
