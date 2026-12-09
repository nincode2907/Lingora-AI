<script>
  /**
   * Một trường sửa tay được ngay tại chỗ. Lưu thì máy chủ ghi bản «sếp sửa»; AI soạn lại cũng không
   * ghi đè bản này.
   *
   * Props: itemId, field, value (chuỗi, hoặc mảng chuỗi khi `list`), origin, label, placeholder,
   * multiline, aiLabel, sourceLabel, ja, onsaved(newValue, itemId lúc bấm lưu).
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
    // Gắn kết quả với từ đã sửa: sếp có thể đã sang thẻ khác khi máy chủ lưu xong.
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
</script>

<div class="field">
  {#if label}
    <div class="label muted small">{label} <OriginBadge origin={shownOrigin} {aiLabel} {sourceLabel} /></div>
  {/if}
  {#if editing}
    <form onsubmit={save}>
      {#if multiline}
        <textarea bind:value={draft} rows="3" class:ja></textarea>
      {:else}
        <input bind:value={draft} class:ja autocomplete="off" />
      {/if}
      {#if list}<p class="muted small hint">Nhiều nghĩa thì cách nhau bằng dấu «;».</p>{/if}
      <div class="row">
        <button class="btn primary" type="submit" disabled={busy}>Lưu</button>
        <button class="btn link" type="button" onclick={cancel} disabled={busy}>Huỷ</button>
      </div>
      {#if error}<p class="error small">{error}</p>{/if}
    </form>
  {:else}
    <div class="view">
      <span class="value" class:ja class:empty={!display}>{display || placeholder}</span>
      {#if !label}<OriginBadge origin={shownOrigin} {aiLabel} {sourceLabel} />{/if}
      <button class="edit" type="button" onclick={start} aria-label="Sửa {label || field}">Sửa</button>
    </div>
  {/if}
</div>

<style>
  .field {
    display: grid;
    gap: 4px;
  }
  .view {
    display: flex;
    align-items: baseline;
    gap: 8px;
    flex-wrap: wrap;
  }
  .value {
    white-space: pre-wrap;
  }
  .value.empty {
    color: var(--muted);
    font-style: italic;
  }
  .edit {
    border: none;
    background: none;
    color: var(--theme);
    font: inherit;
    font-size: 0.85rem;
    padding: 6px 4px;
    cursor: pointer;
    min-height: 32px;
  }
  form {
    display: grid;
    gap: 6px;
  }
  input,
  textarea {
    width: 100%;
    padding: 10px 12px;
    font: inherit;
    font-size: 1rem;
    border: 1px solid var(--line);
    border-radius: 10px;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .hint {
    margin: 0;
  }
</style>
