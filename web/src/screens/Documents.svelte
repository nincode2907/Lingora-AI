<script>
  /**
   * Tài liệu của bạn: nhập bằng cách dán chữ, chọn tệp chữ (giải mã ngay ở trình duyệt: UTF-8,
   * Shift_JIS, EUC-JP) hoặc chọn PDF (máy chủ đọc lớp chữ). Lingora Coach rút từ và mẫu ở nền;
   * bạn duyệt rồi mới thêm vào kho.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import Segmented from '../components/Segmented.svelte';
  import { decodeJapaneseText, encodingLabel } from '../text-decode.js';

  // Mở lại thì hiện ngay danh sách lần trước, rồi tải bản mới (null = chưa tải lần nào).
  const cached = peek('/documents');
  const fromCache = !!cached;

  let items = $state(cached?.items ?? null);
  let maxChars = $state(cached?.max_chars ?? 100000);
  let maxPdfBytes = $state(cached?.max_pdf_bytes ?? 20 * 1024 * 1024);
  let aiEnabled = $state(cached?.ai_enabled ?? false);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);

  // Khu nhập mở sẵn khi chưa có tài liệu nào (trừ khi bạn đã tự đóng/mở).
  let importOpen = $state(cached ? cached.items.length === 0 : false);
  let touched = false;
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
      if (!touched && items.length === 0) importOpen = true;
    } catch (e) {
      error = e.message;
      items ??= [];
    }
    clearTimeout(timer);
    if (!closed && aiEnabled && items?.some((d) => d.progress.pending > 0)) timer = setTimeout(load, POLL_MS);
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
    if (e.code === 'pdf_no_text') return `${e.message} PDF ảnh quét chưa đọc được; sếp chép chữ rồi dán vào ô “Dán chữ”.`;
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

  function toggleImport() {
    touched = true;
    importOpen = !importOpen;
  }

  const MODES = [
    { value: 'paste', label: 'Dán chữ' },
    { value: 'file', label: 'Tệp chữ' },
    { value: 'pdf', label: 'PDF' },
  ];
  const canSubmit = $derived(!busy && (mode === 'pdf' ? !!pdfFile : !!text.trim() && !tooLong));
  const meter = $derived(Math.min(1, count / maxChars));

  const SOURCE_LABEL = { paste: 'Dán chữ', text: 'Tệp chữ', pdf: 'PDF' };
</script>

<header class="page-head">
  <div>
    <h1>Tài liệu</h1>
    {#if items}
      <p>{items.length ? `${items.length} tài liệu đã nhập` : 'Chưa có tài liệu nào'}</p>
    {/if}
  </div>
  <button
    class="btn"
    class:primary={!importOpen}
    class:soft={importOpen}
    aria-expanded={importOpen}
    aria-controls="import-doc"
    onclick={toggleImport}
  >
    <svg class="plus" class:x={importOpen} viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true">
      <path d="M12 5v14M5 12h14" />
    </svg>
    {importOpen ? 'Đóng' : 'Nhập tài liệu'}
  </button>
</header>

<!-- Quy trình ba bước: nói rõ ai làm gì (bạn dán, Coach rút ở nền, bạn chọn). -->
<ol class="steps" aria-label="Cách tài liệu hoạt động">
  <li>
    <span class="n" aria-hidden="true">1</span>
    <span class="t"><strong>Sếp đưa tài liệu vào</strong><span class="muted small">Dán chữ, tải tệp chữ hoặc PDF có lớp chữ.</span></span>
  </li>
  <li class:wait={items && !aiEnabled}>
    <span class="n" aria-hidden="true">2</span>
    <span class="t">
      <strong>{brand.features.coach} rút từ và mẫu</strong>
      <span class="muted small">Chạy ở nền, rồi đối chiếu với từ điển JMdict.{#if items && !aiEnabled}{' '}Đang chờ kết nối.{/if}</span>
    </span>
  </li>
  <li>
    <span class="n" aria-hidden="true">3</span>
    <span class="t"><strong>Sếp chọn mục nào vào ôn</strong><span class="muted small">Không có gì tự thêm vào kho khi sếp chưa duyệt.</span></span>
  </li>
</ol>

{#if items && !aiEnabled}
  <p class="status">
    <i class="dot" aria-hidden="true"></i>
    <span>
      {brand.features.coach} chưa kết nối: tài liệu vẫn lưu được, sẽ chờ và được xử lý ngay khi kết nối.
      <a href="#/ai-admin">Kiểm tra kết nối</a>
    </span>
  </p>
{/if}

<!-- Khu nhập: trượt mở/đóng. -->
<div class="drawer" class:open={importOpen} id="import-doc" inert={!importOpen}>
  <div class="drawer-in">
    <form class="card intake" onsubmit={submit}>
      <Segmented options={MODES} value={mode} onchange={setMode} label="Cách nhập" minItem={110} />

      <div class="field">
        <label for="doc-title">Tên tài liệu (không bắt buộc)</label>
        <input id="doc-title" class="input" bind:value={title} maxlength="120" placeholder="Ví dụ: Thư gửi khách hàng" />
      </div>

      {#if mode === 'file'}
        <label class="drop" class:has={!!encoding}>
          <input class="sr" type="file" accept=".txt,.text,.csv,.md,text/plain" onchange={pickText} />
          <span class="drop-ic" aria-hidden="true">
            <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5" /></svg>
          </span>
          <span class="drop-t">
            <strong>{fileName || 'Chọn tệp chữ'}</strong>
            <span class="muted small">
              {#if encoding}Đã đọc theo mã {encodingLabel(encoding)}; xem lại đoạn đầu bên dưới.{:else}Tệp .txt (UTF-8, Shift_JIS hoặc EUC-JP){/if}
            </span>
          </span>
        </label>
      {/if}

      {#if mode === 'pdf'}
        <label class="drop" class:has={!!pdfFile}>
          <input class="sr" type="file" accept="application/pdf,.pdf" onchange={pickPdf} />
          <span class="drop-ic" aria-hidden="true">
            <svg viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5" /></svg>
          </span>
          <span class="drop-t">
            <strong>{pdfFile ? pdfFile.name : 'Chọn tệp PDF'}</strong>
            <span class="muted small">PDF có lớp chữ (PDF ảnh quét chưa đọc được), tối đa {Math.round(maxPdfBytes / 1024 / 1024)} MB</span>
          </span>
        </label>
      {:else}
        <div class="field">
          <label for="doc-text">Nội dung</label>
          <textarea id="doc-text" class="ja" bind:value={text} rows="8" placeholder="Dán chữ tiếng Nhật vào đây"></textarea>
          <div class="meter-row">
            <div class="progress meter" class:over={tooLong} style="--p: {meter}"></div>
            <span class="small" class:over-t={tooLong} class:muted={!tooLong}>
              {count.toLocaleString('vi-VN')} / {maxChars.toLocaleString('vi-VN')} ký tự
            </span>
          </div>
          {#if tooLong}<p class="small over-t">Dài quá, sếp chia nhỏ rồi nhập từng phần.</p>{/if}
        </div>
      {/if}

      {#if error}<p class="error">{error}</p>{/if}
      {#if notice}<p class="muted small">{notice}</p>{/if}

      <div class="submit">
        <button class="btn primary" type="submit" disabled={!canSubmit}>
          {busy ? 'Đang lưu…' : 'Nhập tài liệu'}
        </button>
      </div>
    </form>
  </div>
</div>

<div class="section-head"><h2>Đã nhập</h2></div>

{#if items === null}
  <div class="stack" aria-hidden="true">
    {#each [0, 1, 2] as n (n)}
      <div class="skeleton sk-doc"></div>
    {/each}
  </div>
{:else if items.length === 0}
  <div class="card empty">
    <span class="empty-icon ja" aria-hidden="true">文</span>
    <h3>Chưa có tài liệu nào</h3>
    <p>Dán một đoạn chữ hoặc chọn tệp ở khung phía trên. Từ và mẫu ngữ pháp Coach rút ra sẽ hiện ở đây để sếp duyệt.</p>
  </div>
{:else}
  <ul class="docs">
    {#each items as d, i (d.id)}
      <li class:reveal={!fromCache} style="--i: {Math.min(i, 8)}">
        <a class="card doc" href={`#/document/${d.id}`}>
          <span class="ic" class:pdf={d.source_kind === 'pdf'} aria-hidden="true">
            {d.source_kind === 'pdf' ? 'PDF' : d.source_kind === 'text' ? 'TXT' : 'Aa'}
          </span>
          <span class="body">
            <strong class="title">{d.title}</strong>
            <span class="meta small muted">
              {SOURCE_LABEL[d.source_kind] ?? d.source_kind} · {d.char_count.toLocaleString('vi-VN')} ký tự
            </span>
            {#if d.progress.pending > 0}
              <span class="state">
                <span class="badge warn">Đang rút từ {d.progress.done}/{d.progress.chunks} đoạn</span>
                <span class="progress thin" style="--p: {d.progress.chunks ? d.progress.done / d.progress.chunks : 0}"></span>
              </span>
            {:else}
              <span class="state">
                {#if d.accepted > 0}
                  <span class="badge ok">Đã thêm {d.accepted} mục</span>
                {:else if d.candidates > 0}
                  <span class="badge warn">Chờ sếp duyệt</span>
                {:else}
                  <span class="badge">Chưa rút được mục nào</span>
                {/if}
                <span class="small muted">{d.candidates} mục rút ra</span>
                {#if d.progress.failed}<span class="badge bad">{d.progress.failed} đoạn lỗi</span>{/if}
              </span>
            {/if}
          </span>
          <svg class="chev" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>
        </a>
      </li>
    {/each}
  </ul>
{/if}

<style>
  .plus {
    transition: transform var(--dur) var(--ease-spring);
  }
  .plus.x {
    transform: rotate(45deg);
  }
  .steps {
    list-style: none;
    margin: 0 0 16px;
    padding: 0;
    display: grid;
    gap: 10px;
  }
  .steps li {
    display: flex;
    gap: 12px;
    align-items: flex-start;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--card);
  }
  .steps .n {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-weight: 750;
    font-size: var(--fs-sm);
  }
  .steps li.wait .n {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .steps .t {
    display: grid;
    gap: 1px;
    min-width: 0;
  }
  @media (min-width: 640px) {
    .steps {
      grid-template-columns: repeat(3, minmax(0, 1fr));
    }
  }
  .status {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    margin: 0 0 16px;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .status .dot {
    flex: none;
    width: 8px;
    height: 8px;
    margin-top: 7px;
    border-radius: 50%;
    background: var(--warn);
  }

  /* Trượt mở/đóng bằng hàng lưới 0fr → 1fr. */
  .drawer {
    display: grid;
    grid-template-rows: 0fr;
    transition:
      grid-template-rows var(--dur-slow) var(--ease-out),
      margin var(--dur-slow) var(--ease-out);
  }
  .drawer.open {
    grid-template-rows: 1fr;
    margin-bottom: 8px;
  }
  .drawer-in {
    min-height: 0;
    overflow: hidden;
    margin: -4px;
    padding: 4px;
  }
  .drawer:not(.open) .drawer-in {
    visibility: hidden;
    transition: visibility 0s var(--dur-slow);
  }

  .intake {
    display: grid;
    gap: 16px;
    padding: 16px;
  }
  @media (min-width: 768px) {
    .intake {
      padding: 22px;
    }
  }
  textarea {
    min-height: 180px;
    font-size: 1.05rem;
    line-height: 1.6;
    resize: vertical;
  }

  /* Ô chọn tệp: cả khối là nhãn bấm được, ô input thật ẩn nhưng vẫn focus được bằng bàn phím. */
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    overflow: hidden;
  }
  .drop {
    position: relative;
    display: flex;
    align-items: center;
    gap: 14px;
    min-height: 88px;
    padding: 14px 16px;
    border: 1.5px dashed var(--line-strong);
    border-radius: var(--radius);
    background: var(--surface-2);
    cursor: pointer;
    transition:
      border-color var(--dur-fast),
      background-color var(--dur-fast);
  }
  .drop:focus-within {
    border-color: var(--theme);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--theme) 18%, transparent);
  }
  .drop.has {
    border-style: solid;
    border-color: color-mix(in srgb, var(--theme) 40%, transparent);
    background: var(--theme-soft);
  }
  @media (hover: hover) {
    .drop:hover {
      border-color: var(--theme);
      background: var(--theme-soft);
    }
  }
  .drop-ic {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 12px;
    background: var(--card);
    color: var(--theme);
  }
  .drop-t {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .drop-t strong {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meter-row {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .meter {
    flex: 1;
    height: 6px;
  }
  .meter.over::after {
    background: var(--danger);
  }
  .meter-row span {
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .over-t {
    color: var(--danger);
  }

  .submit {
    display: flex;
  }
  .submit .btn {
    width: 100%;
  }
  @media (min-width: 560px) {
    .submit {
      justify-content: flex-end;
    }
    .submit .btn {
      width: auto;
      min-width: 200px;
    }
  }

  /* Danh sách tài liệu */
  .sk-doc {
    height: 96px;
    border-radius: var(--radius);
  }
  .docs {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 10px;
  }
  .doc {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 14px 14px 16px;
  }
  .ic {
    flex: none;
    display: grid;
    place-items: center;
    width: 48px;
    height: 48px;
    border-radius: 14px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-sm);
    font-weight: 750;
    letter-spacing: 0.02em;
  }
  .ic.pdf {
    background: var(--danger-soft);
    color: var(--danger);
  }
  .body {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .title {
    letter-spacing: -0.01em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .state {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    margin-top: 4px;
  }
  .thin {
    flex: 1;
    min-width: 60px;
    height: 5px;
  }
  .chev {
    flex: none;
    color: var(--faint);
    transition:
      transform var(--dur) var(--ease),
      color var(--dur-fast);
  }
  @media (hover: hover) {
    .doc:hover .chev {
      color: var(--theme);
      transform: translateX(3px);
    }
  }
</style>
