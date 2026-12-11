<script module>
  let seq = 0;
</script>

<script>
  /**
   * Lớp khoa học trong bài học, ba tầng, không bao giờ tự bật cửa sổ hay giành focus:
   *   Tầng 1: một dòng nhỏ, nhạt: biểu tượng + tên phương pháp (nhiều phương pháp thì tên đầu và “+N”).
   *   Tầng 2: bấm dòng đó thì mở ngay bên dưới (không phải hộp thoại): tên, thuật ngữ tiếng Anh, mức
   *           bằng chứng và một câu vì sao áp dụng ở tình huống này.
   *   Tầng 3: trong tầng 2 có liên kết “Nguồn nghiên cứu và giới hạn” tới #/science#<id>.
   * Tuỳ chọn hiển thị (science-display): “Ẩn” thì không dựng gì; “Tối giản” (mặc định) như trên;
   * “Chi tiết” thì câu lý do hiện luôn, vẫn gọn.
   *
   * Props: ids (mảng id) hoặc id (một id), situation (một mã trong SITUATIONS của science.js),
   * tone ("dark" cho nền xanh đậm), reason (câu do nơi gọi đưa vào, thay câu có sẵn; để dành cho lý do
   * do Coach chọn).
   */
  import { methodById, whyHere, evidenceLabel } from '../science.js';
  import { scienceDisplay } from '../science-display.svelte.js';

  let { ids = undefined, id = undefined, situation = '', tone = 'light', reason = '' } = $props();

  const uid = `sci-${++seq}`;
  const methods = $derived(
    [...new Set(ids ?? (id ? [id] : []))].map(methodById).filter(Boolean),
  );
  const mode = $derived(scienceDisplay.mode);
  const detail = $derived(mode === 'detail');

  let open = $state(false);
  let line = $state();
  let root = $state();

  // Một câu lý do cho mỗi phương pháp; nơi gọi đưa `reason` thì dùng câu đó, hiện một lần.
  const reasons = $derived(
    reason ? [] : methods.map((m) => ({ m, text: whyHere(m, situation) })).filter((r) => r.text),
  );
  const showPanel = $derived(open || (detail && (reason || reasons.length > 0)));

  function onkeydown(e) {
    if (e.key !== 'Escape' || !open) return;
    open = false;
    // Đang ở trong phần mở ra thì trả focus về nút; đang ở nút thì giữ nguyên.
    if (root?.contains(document.activeElement) && document.activeElement !== line) line?.focus();
  }
</script>

{#if mode !== 'hide' && methods.length}
  <!-- Phím Esc chỉ đóng phần mở ra; chính nút và liên kết bên trong là phần tương tác. -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="sci" class:dark={tone === 'dark'} role="group" aria-label="Phương pháp học" bind:this={root} {onkeydown} data-testid="science-indicator">
    <button
      type="button"
      class="line"
      bind:this={line}
      aria-expanded={open}
      aria-controls={showPanel ? uid : undefined}
      onclick={() => (open = !open)}
    >
      <svg class="ic" viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
        <circle cx="8" cy="8" r="6.2" fill="none" stroke="currentColor" stroke-width="1.5" />
        <path d="M8 7.2v3.6M8 5v.01" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" />
      </svg>
      <span class="names">{methods[0].name}</span>
      {#if methods.length > 1}<span class="more" aria-label="và {methods.length - 1} phương pháp khác">+{methods.length - 1}</span>{/if}
      <svg class="chev" class:up={open} viewBox="0 0 16 16" width="11" height="11" aria-hidden="true">
        <path d="M4 6.2l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" />
      </svg>
    </button>

    {#if showPanel}
      <div class="panel" id={uid}>
        {#if open}
          {#each methods as m (m.id)}
            {@const why = reason ? '' : whyHere(m, situation)}
            <div class="item">
              <p class="head">
                <strong>{m.name}</strong>
                <span class="term">{m.term}</span>
              </p>
              <p class="ev">{evidenceLabel(m)}</p>
              {#if why}<p class="why">{why}</p>{/if}
              <a class="src" href="#/science#{m.id}">Nguồn nghiên cứu và giới hạn</a>
            </div>
          {/each}
          {#if reason}<p class="why">{reason}</p>{/if}
        {:else}
          <!-- Chế độ chi tiết, chưa bấm: chỉ câu lý do, gọn. Nhiều phương pháp thì kèm tên. -->
          {#if reason}
            <p class="why">{reason}</p>
          {:else}
            {#each reasons as r (r.m.id)}
              <p class="why">{#if reasons.length > 1}<strong>{r.m.name}.</strong> {/if}{r.text}</p>
            {/each}
          {/if}
        {/if}
      </div>
    {/if}
  </div>
{/if}

<style>
  .sci {
    display: grid;
    justify-items: start;
    max-width: 100%;
    min-width: 0;
    color: var(--muted);
  }
  /* Nhìn là một dòng chữ nhỏ, nhưng vùng chạm cao 44px (lề âm để không làm bố cục cao thêm). */
  .line {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    max-width: 100%;
    min-height: 44px;
    margin: -12px 0;
    padding: 0 8px 0 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 1.3;
    cursor: pointer;
    touch-action: manipulation;
  }
  .line .names {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .line .more {
    flex: none;
    font-weight: 700;
    color: var(--theme-ink);
  }
  .line svg {
    flex: none;
  }
  .chev {
    opacity: 0.7;
    transition: transform var(--dur-fast);
  }
  .chev.up {
    transform: rotate(180deg);
  }
  .line:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: -2px;
    border-radius: 6px;
  }
  @media (hover: hover) {
    .line:hover {
      color: var(--theme-ink);
    }
  }

  .panel {
    display: grid;
    gap: 10px;
    justify-self: stretch;
    margin-top: 16px;
    padding: 9px 12px;
    border-left: 2px solid var(--theme);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    background: var(--theme-soft);
    color: var(--text);
    font-size: var(--fs-sm);
    line-height: 1.45;
    animation: lg-rise var(--dur) var(--ease-out) backwards;
  }
  .panel p {
    margin: 0;
  }
  .item {
    display: grid;
    gap: 3px;
  }
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 0 8px;
  }
  .term {
    color: var(--muted);
    font-style: italic;
    font-size: var(--fs-xs);
  }
  .ev {
    color: var(--theme-ink);
    font-size: var(--fs-xs);
    font-weight: 650;
  }
  .src {
    justify-self: start;
    display: inline-flex;
    align-items: center;
    min-height: 32px;
    font-size: var(--fs-xs);
    font-weight: 650;
    color: var(--theme-ink);
    text-underline-offset: 3px;
  }

  /* Trên nền xanh đậm (hero). */
  .dark {
    color: rgba(255, 255, 255, 0.82);
  }
  .dark .line .more {
    color: #e6fbf2;
  }
  .dark .line:focus-visible {
    outline-color: #fff;
  }
  @media (hover: hover) {
    .dark .line:hover {
      color: #fff;
    }
  }
  .dark .panel {
    border-left-color: rgba(255, 255, 255, 0.55);
    background: rgba(255, 255, 255, 0.12);
    color: #f1fdf8;
  }
  .dark .term {
    color: rgba(255, 255, 255, 0.75);
  }
  .dark .ev,
  .dark .src {
    color: #e6fbf2;
  }
</style>
