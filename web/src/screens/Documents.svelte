<script>
  /**
   * Tài liệu của sếp: nhập bằng cách dán chữ, chọn tệp chữ (giải mã ngay ở trình duyệt: UTF-8,
   * Shift_JIS, EUC-JP) hoặc chọn PDF (máy chủ đọc lớp chữ). Lingora Coach rút từ và mẫu ở nền;
   * sếp duyệt rồi mới thêm vào kho.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { decodeJapaneseText, encodingLabel } from '../text-decode.js';

  let items = $state([]);
  let maxChars = $state(100000);
  let maxPdfBytes = $state(20 * 1024 * 1024);
  let aiEnabled = $state(false);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);

  let mode = $state('paste');
  let title = $state('');
  let text = $state('');
  let fileName = $state('');
  let encoding = $state('');
  let pdfFile = $state(null);

  const count = $derived([...text].length);
  const tooLong = $derived(count > maxChars);

  const POLL_MS = 5000;
  let timer = null;
  let closed = false;

  async function load() {
    try {
      const out = await api.documents();
      items = out.items;
      maxChars = out.max_chars;
      maxPdfBytes = out.max_pdf_bytes;
      aiEnabled = out.ai_enabled;
    } catch (e) {
      error = e.message;
    }
    clearTimeout(timer);
    if (!closed && aiEnabled && items.some((d) => d.progress.pending > 0)) timer = setTimeout(load, POLL_MS);
  }

  onMount(() => {
    load();
    return () => {
      closed = true;
      clearTimeout(timer);
    };
  });

  async function pickText(event) {
    error = '';
    const file = event.currentTarget.files?.[0];
    if (!file) return;
    try {
      const out = decodeJapaneseText(await file.arrayBuffer());
      text = out.text;
      encoding = out.encoding;
      fileName = file.name;
      if (!title) title = file.name.replace(/\.[^.]+$/, '');
    } catch (e) {
      error = e.message;
      text = '';
      encoding = '';
    }
  }

  function pickPdf(event) {
    error = '';
    const file = event.currentTarget.files?.[0] ?? null;
    if (file && file.size > maxPdfBytes) {
      error = `Tệp PDF lớn quá ${Math.round(maxPdfBytes / 1024 / 1024)} MB.`;
      pdfFile = null;
      return;
    }
    pdfFile = file;
    if (file && !title) title = file.name.replace(/\.pdf$/i, '');
  }

  function explain(e) {
    if (e.code === 'pdf_unsupported') return `${e.message}`;
    if (e.code === 'pdf_no_text') return `${e.message} PDF ảnh quét chưa đọc được; sếp chép chữ rồi dán vào ô «Dán chữ».`;
    return e.message;
  }

  async function submit(event) {
    event.preventDefault();
    busy = true;
    error = '';
    notice = '';
    try {
      let out;
      if (mode === 'pdf') {
        if (!pdfFile) throw new Error('Sếp chọn một tệp PDF trước.');
        out = await api.uploadPdf(pdfFile, title.trim());
      } else {
        out = await api.createDocument({
          title: title.trim() || null,
          text,
          source_kind: mode === 'file' ? 'text' : 'paste',
          file_name: mode === 'file' ? fileName : null,
        });
      }
      location.hash = `#/document/${out.id}`;
    } catch (e) {
      error = explain(e);
    } finally {
      busy = false;
    }
  }

  function setMode(m) {
    mode = m;
    error = '';
  }

  const SOURCE_LABEL = { paste: 'Dán chữ', text: 'Tệp chữ', pdf: 'PDF' };
</script>

<h1>Tài liệu</h1>
<p class="muted small">
  Nhập tài liệu tiếng Nhật của sếp; {brand.features.coach} rút từ và mẫu ngữ pháp ở nền, app đối chiếu với
  từ điển JMdict. Sếp duyệt rồi mới thêm vào kho.
</p>

{#if !aiEnabled}
  <p class="ai small off">
    Chưa nối codex-server: tài liệu vẫn lưu được, việc rút từ nằm chờ tới khi nối.
  </p>
{/if}

<form class="card intake" onsubmit={submit}>
  <div class="tabs" role="tablist">
    <button type="button" role="tab" class:active={mode === 'paste'} aria-selected={mode === 'paste'} onclick={() => setMode('paste')}>Dán chữ</button>
    <button type="button" role="tab" class:active={mode === 'file'} aria-selected={mode === 'file'} onclick={() => setMode('file')}>Tệp chữ</button>
    <button type="button" role="tab" class:active={mode === 'pdf'} aria-selected={mode === 'pdf'} onclick={() => setMode('pdf')}>PDF</button>
  </div>

  <label>
    <span class="small muted">Tên tài liệu (không bắt buộc)</span>
    <input bind:value={title} maxlength="120" placeholder="Ví dụ: Thư gửi khách hàng" />
  </label>

  {#if mode === 'file'}
    <label>
      <span class="small muted">Tệp .txt (UTF-8, Shift_JIS hoặc EUC-JP)</span>
      <input type="file" accept=".txt,.text,.csv,.md,text/plain" onchange={pickText} />
    </label>
    {#if encoding}
      <p class="small muted">Đã đọc «{fileName}» theo mã {encodingLabel(encoding)}. Xem lại đoạn đầu bên dưới.</p>
    {/if}
  {/if}

  {#if mode === 'pdf'}
    <label>
      <span class="small muted">Tệp PDF có lớp chữ (PDF ảnh quét chưa đọc được)</span>
      <input type="file" accept="application/pdf,.pdf" onchange={pickPdf} />
    </label>
  {:else}
    <textarea class="ja" bind:value={text} rows="8" placeholder="Dán chữ tiếng Nhật vào đây"></textarea>
    <p class="small" class:error={tooLong} class:muted={!tooLong}>
      {count.toLocaleString('vi-VN')} / {maxChars.toLocaleString('vi-VN')} ký tự
      {#if tooLong}— dài quá, sếp chia nhỏ rồi nhập từng phần.{/if}
    </p>
  {/if}

  {#if error}<p class="error">{error}</p>{/if}
  {#if notice}<p class="muted small">{notice}</p>{/if}

  <button
    class="btn primary block"
    type="submit"
    disabled={busy || (mode === 'pdf' ? !pdfFile : !text.trim() || tooLong)}
  >
    {busy ? 'Đang lưu…' : 'Nhập tài liệu'}
  </button>
</form>

<h2>Đã nhập</h2>
{#if items.length === 0}
  <p class="muted small">Chưa có tài liệu nào.</p>
{:else}
  <ul class="docs">
    {#each items as d (d.id)}
      <li class="card">
        <a href={`#/document/${d.id}`}><strong>{d.title}</strong></a>
        <div class="small muted">
          {SOURCE_LABEL[d.source_kind] ?? d.source_kind} · {d.char_count.toLocaleString('vi-VN')} ký tự ·
          {#if d.progress.pending > 0}
            đang rút từ {d.progress.done}/{d.progress.chunks} đoạn
          {:else}
            {d.candidates} mục rút ra, đã thêm {d.accepted}
          {/if}
          {#if d.progress.failed}<span class="error"> · {d.progress.failed} đoạn lỗi</span>{/if}
        </div>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .intake {
    display: grid;
    gap: 10px;
  }
  .tabs {
    display: flex;
    gap: 4px;
  }
  .tabs button {
    flex: 1;
    min-height: 44px;
    border: 1px solid var(--border, #ccc);
    border-radius: var(--radius);
    background: var(--card);
    font: inherit;
    cursor: pointer;
  }
  .tabs button.active {
    border-color: var(--theme);
    color: var(--theme);
    font-weight: 600;
  }
  label {
    display: grid;
    gap: 4px;
  }
  input:not([type='file']),
  textarea {
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    padding: 8px;
  }
  input:not([type='file']) {
    min-height: 44px;
  }
  textarea {
    font-size: 1.05rem;
    resize: vertical;
  }
  .docs {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .ai.off {
    color: var(--muted);
  }
</style>
