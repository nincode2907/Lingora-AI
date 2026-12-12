<script>
  /**
   * Đường đi của Lingora Path: các chương (cấp JLPT) nối nhau, chương đang ở mở sẵn với các nút tròn
   * uốn lượn trái–phải, chương đã xong gộp thành một dòng, chương sắp tới là thẻ gập mở được. Nút
   * không bị khoá: chạm nút nào cũng xem được (onselect). Dữ liệu `path` do máy chủ dựng bằng luật;
   * `ghost` là bản mờ khi chưa có lộ trình.
   *
   * Hiệu ứng (tắt khi người dùng chọn giảm chuyển động): đoạn nối đã đi vẽ dần khi vào màn, nút hiện
   * lần lượt khi cuộn tới, nút hiện tại nhấp nhô nhẹ với vòng sáng lan ra, dấu kiểm bật lên, chương mở
   * và gập mượt.
   */
  import { onMount } from 'svelte';
  import {
    chapterEyebrow,
    chapterTotals,
    dayRange,
    doneFraction,
    doneRatio,
    expandedChapters,
    labelSide,
    monthRange,
    nodeGlyph,
    doneTone,
    nodeXs,
    pathD,
  } from '../path-view.js';

  // `examDate`: ngày thi; chương dự kiến bắt đầu sau ngày thi được ghi rõ (đường đi dài hơn kỳ thi).
  let { path, selected = null, onselect = () => {}, ghost = false, examDate = null } = $props();
  const afterExam = (ch) => Boolean(examDate && ch.start && ch.start > examDate);

  /** Chiều cao một hàng nút (px) và bề rộng tối đa của đường. */
  const ROW = 124;
  /** Số nút hiện thêm mỗi lần bấm «Hiện thêm». */
  const PAGE = 8;
  /** Lúc đầu chỉ hiện nút hiện tại và 2 nút kế (khối «Hành trình» vừa một màn 1440×900); phần còn lại
   *  mở bằng «Hiện thêm». */
  const FIRST = 2;

  let toggled = $state({});
  /** Số nút hiện sau nút hiện tại (hoặc từ đầu chương nếu chưa tới) của từng chương. */
  let more = $state({});
  let foldedOpen = $state({});
  let widths = $state({});
  let drawn = $state(false);

  const open = $derived(expandedChapters(path, toggled));

  onMount(() => {
    // Vẽ đoạn nối sau khi đã dựng, để chuyển động chạy từ đầu.
    const id = requestAnimationFrame(() => requestAnimationFrame(() => (drawn = true)));
    return () => cancelAnimationFrame(id);
  });

  /** Nút hiện dần khi cuộn tới; trình duyệt không có IntersectionObserver thì hiện ngay. */
  function reveal(el, delay = 0) {
    el.style.setProperty('--d', `${delay}ms`);
    if (typeof IntersectionObserver === 'undefined') {
      el.dataset.in = '1';
      return {};
    }
    const io = new IntersectionObserver(
      (entries) => {
        if (entries.some((e) => e.isIntersecting)) {
          el.dataset.in = '1';
          io.disconnect();
        }
      },
      { rootMargin: '0px 0px -4% 0px' },
    );
    io.observe(el);
    return { destroy: () => io.disconnect() };
  }

  function toggle(level) {
    toggled = { ...toggled, [level]: !open[level] };
  }

  /** Phần nút của chương đang hiện: gập các nút đã xong phía trên nút hiện tại. */
  function windowOf(ch) {
    const nodes = ch.nodes ?? [];
    const cur = nodes.findIndex((n) => n.status === 'current');
    const start = foldedOpen[ch.level] || cur < 2 ? 0 : cur - 1;
    const base = cur >= 0 ? cur : 0;
    const end = Math.min(nodes.length, Math.max(start, base) + 1 + (more[ch.level] ?? FIRST));
    return { start, end, nodes: nodes.slice(start, end), hiddenAbove: start, hiddenBelow: nodes.length - end };
  }

  function statusText(n) {
    if (n.unit && n.status === 'done') return n.unit.phase === 'solid' ? 'đã vững' : 'đã học hết, đang củng cố';
    if (n.status === 'done') return 'đã xong';
    if (n.status === 'current') return 'đang ở đây';
    return 'sắp tới';
  }

  /** Hai dòng nhỏ dưới nhãn: số mục, rồi khoảng ngày dự kiến (nút chưa xong). */
  function nodeMeta(n) {
    if (n.total <= 0) return [];
    const when = n.status === 'done' ? '' : dayRange(n.start, n.end);
    const unit = n.unit ? `Unit ${n.unit.seq}` : '';
    const phase = n.unit && n.status === 'done' && n.unit.phase !== 'solid' ? 'đang củng cố' : '';
    return [unit, `${n.total} mục`, phase || when].filter(Boolean);
  }
</script>

{#snippet check()}
  <svg class="check" width="30" height="30" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5.5 12.5 4.2 4.2 8.8-9.4" /></svg>
{/snippet}

{#snippet star()}
  <svg width="30" height="30" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M12 2.6l2.8 5.9 6.4.8-4.7 4.4 1.2 6.4L12 17l-5.7 3.1 1.2-6.4-4.7-4.4 6.4-.8z" /></svg>
{/snippet}

{#snippet chev()}
  <svg class="chev" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
{/snippet}

<div class="path-map" class:ghost>
  {#each path.chapters as ch (ch.level)}
    {@const isOpen = open[ch.level]}
    {@const tot = chapterTotals(ch)}
    {@const win = windowOf(ch)}
    {@const w = widths[ch.level] || 328}
    {@const pcts = nodeXs(win.nodes.length)}
    {@const xs = pcts.map((p) => (p * w) / 100)}
    {@const frac = doneFraction(win.nodes)}
    <section class="chap {ch.status}" class:open={isOpen} aria-label="{chapterEyebrow(ch)}: {ch.title}">
      <button class="chap-head" type="button" aria-expanded={isOpen} onclick={() => toggle(ch.level)}>
        {#if ch.status === 'done'}
          <span class="tick" aria-hidden="true">{@render check()}</span>
        {/if}
        <span class="head-text">
          <span class="eyebrow">{chapterEyebrow(ch)}</span>
          <strong class="title">{ch.title}</strong>
          {#if ch.ghost}
            <span class="sub muted small">Sẽ xếp sau bài dò</span>
          {:else if ch.status === 'done'}
            <span class="sub muted small">Đã xong · {tot.done}/{tot.total} mục</span>
          {:else if ch.status === 'current'}
            <span class="sub muted small">{tot.done}/{tot.total} mục{ch.start ? ` · ${monthRange(ch.start, ch.core_end ?? ch.end)}` : ''}</span>
          {:else}
            <!-- Cấp phía trước thu gọn, không khoá: một dòng trạng thái, mở ra mới thấy các chặng. -->
            <span class="sub muted small">{ch === path.chapters[path.chapters.length - 1] ? 'Mục tiêu' : 'Phía trước'} · {ch.node_count} chặng{ch.start ? ` · ${monthRange(ch.start, ch.core_end ?? ch.end)}` : ''}</span>
            {#if afterExam(ch)}<span class="after-exam small">Dự kiến bắt đầu sau ngày thi</span>{/if}
          {/if}
        </span>
        {@render chev()}
        {#if ch.status === 'current' && !ch.ghost}
          <span class="bar progress" style="--p: {doneRatio(tot.done, tot.total)}" aria-hidden="true"></span>
        {/if}
      </button>

      <div class="chap-body">
        <div class="chap-inner" inert={!isOpen}>
          {#if win.hiddenAbove > 0}
            <button class="fold" type="button" onclick={() => (foldedOpen = { ...foldedOpen, [ch.level]: true })}>
              Đã xong {win.hiddenAbove} chặng · xem lại
            </button>
          {/if}
          <div class="track" style="height: {win.nodes.length * ROW}px" bind:clientWidth={widths[ch.level]}>
            {#if win.nodes.length > 1}
              <svg class="wire" width={w} height={win.nodes.length * ROW} viewBox="0 0 {w} {win.nodes.length * ROW}" aria-hidden="true">
                <path class="rail" d={pathD(xs, ROW)} />
                {#if frac > 0 && !ghost}
                  <path class="fill" d={pathD(xs, ROW)} pathLength="100" style="stroke-dashoffset: {drawn ? 100 - frac * 100 : 100}" />
                {/if}
              </svg>
            {/if}
            {#each win.nodes as n, i (n.id)}
              {@const x = xs[i]}
              {@const side = labelSide(pcts[i])}
              <div
                class="slot {n.status}"
                class:star={n.star}
                style="left: {x}px; top: {(i + 0.5) * ROW}px; --maxw: {Math.max(84, side === 'right' ? w - x - 52 : x - 52)}px"
                use:reveal={Math.min(i, 6) * 70}
              >
                <div class="float">
                  {#if n.status === 'current' && !ghost}<span class="pill" aria-hidden="true">BẮT ĐẦU</span>{/if}
                  <button
                    class="node {n.status}"
                    class:star={n.star}
                    class:learned={n.status === 'done' && doneTone(n) === 'learned'}
                    class:sel={selected === n.id}
                    type="button"
                    disabled={ghost}
                    aria-pressed={selected === n.id}
                    aria-label="{n.label}, {statusText(n)}"
                    onclick={() => onselect(n.id)}
                  >
                    {#if n.star}
                      <span class="ico">{@render star()}</span>
                    {:else if n.status === 'done'}
                      {@render check()}
                    {:else}
                      <span class="glyph ja" aria-hidden="true">{nodeGlyph(n)}</span>
                    {/if}
                  </button>
                </div>
                <span class="lab {side}" class:faint={n.status === 'upcoming'}>
                  <strong>{n.label}</strong>
                  {#if !ghost}{#each nodeMeta(n) as m (m)}<span class="meta">{m}</span>{/each}{/if}
                </span>
              </div>
            {/each}
          </div>
          {#if win.hiddenBelow > 0}
            <button class="fold more" type="button" onclick={() => (more = { ...more, [ch.level]: (more[ch.level] ?? FIRST) + PAGE })}>
              Hiện thêm {Math.min(PAGE, win.hiddenBelow)} chặng · còn {win.hiddenBelow}
            </button>
          {/if}
        </div>
      </div>
    </section>
  {/each}
</div>

<style>
  .path-map {
    --gold: #e0a21b;
    --gold-deep: #b97f00;
    --gold-soft: #fdf1cf;
    --depth: color-mix(in srgb, var(--theme) 62%, #000);
    --grey: #e6eeeb;
    --grey-depth: #cbd8d3;
    display: grid;
    gap: 12px;
  }

  .after-exam {
    color: var(--warn);
    font-weight: 600;
  }

  /* ---- Chương ---- */
  .chap {
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--card);
    box-shadow: var(--shadow-sm);
    overflow: hidden;
  }
  .chap.current {
    border-color: color-mix(in srgb, var(--theme) 28%, var(--line));
  }
  .chap-head {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    gap: 4px 12px;
    width: 100%;
    min-height: 64px;
    padding: 14px 16px;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    touch-action: manipulation;
  }
  .chap.current .chap-head {
    padding-bottom: 20px;
    background: linear-gradient(135deg, color-mix(in srgb, var(--theme) 12%, #fff), var(--card) 80%);
  }
  .chap.done .chap-head {
    min-height: 56px;
    padding-top: 10px;
    padding-bottom: 10px;
  }
  .chap.done .chap-head {
    grid-template-columns: auto minmax(0, 1fr) auto;
  }
  .head-text {
    display: grid;
    gap: 1px;
    min-width: 0;
  }
  .head-text .eyebrow {
    margin: 0;
    color: var(--theme);
  }
  .chap.upcoming .head-text .eyebrow {
    color: var(--faint);
  }
  .title {
    font-size: var(--fs-lg);
    line-height: 1.25;
  }
  .chap.done .title {
    color: var(--muted);
    font-size: var(--fs-md);
  }
  .tick {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: var(--theme);
    color: #fff;
  }
  .tick :global(svg) {
    width: 18px;
    height: 18px;
  }
  .chev {
    color: var(--muted);
    transition: transform var(--dur) var(--ease);
  }
  .chap.open .chev {
    transform: rotate(180deg);
  }
  .chap-head .bar {
    grid-column: 1 / -1;
    margin-top: 6px;
  }

  /* Mở và gập mượt: hàng lưới đổi từ 0fr sang 1fr. */
  .chap-body {
    display: grid;
    grid-template-rows: 0fr;
    transition: grid-template-rows var(--dur) var(--ease-out);
  }
  .chap.open .chap-body {
    grid-template-rows: 1fr;
  }
  .chap-inner {
    min-height: 0;
    overflow: hidden;
    padding: 0 16px;
  }
  .chap.open .chap-inner {
    padding-bottom: 14px;
  }
  .chap-inner > :first-child {
    margin-top: 4px;
  }
  /* Nhãn «BẮT ĐẦU» nổi phía trên ô đầu tiên: chừa chỗ để đầu chương không che. */
  .chap-inner > .track:first-child {
    margin-top: 32px;
  }

  .fold {
    display: block;
    width: 100%;
    min-height: 40px;
    margin: 8px 0;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    color: var(--muted);
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 600;
    cursor: pointer;
  }
  .fold.more {
    margin-top: 12px;
  }
  @media (hover: hover) {
    .fold:hover {
      color: var(--theme-ink);
      border-color: var(--theme);
    }
  }

  /* ---- Đường uốn ---- */
  .track {
    position: relative;
    max-width: 440px;
    margin: 0 auto;
    padding-top: 0;
  }
  .wire {
    position: absolute;
    left: 0;
    top: 0;
    overflow: visible;
    pointer-events: none;
  }
  .rail,
  .fill {
    fill: none;
    stroke-width: 8;
    stroke-linecap: round;
  }
  .rail {
    stroke: var(--grey);
  }
  .fill {
    stroke: var(--theme);
    stroke-dasharray: 100;
    transition: stroke-dashoffset 1100ms var(--ease-out) 250ms;
  }

  /* ---- Nút ---- */
  .slot {
    position: absolute;
    width: 0;
    height: 0;
    opacity: 0;
    transform: translateY(14px) scale(0.86);
    transition:
      opacity var(--dur) var(--ease-out) var(--d, 0ms),
      transform var(--dur-slow) var(--ease-spring) var(--d, 0ms);
  }
  .slot:global([data-in]) {
    opacity: 1;
    transform: none;
  }
  .float {
    position: absolute;
    left: 0;
    top: 0;
    transform: translate(-50%, -50%);
  }
  .slot.current .float {
    animation: path-float 2.8s ease-in-out infinite;
  }
  .node {
    position: relative;
    display: grid;
    place-items: center;
    width: 66px;
    height: 66px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--grey);
    color: var(--faint);
    box-shadow: 0 6px 0 var(--grey-depth);
    /* Độ dày phần đế nổi (box-shadow phía dưới): các vòng quanh nút tính cả phần này để nằm giữa khối. */
    --lift: 6px;
    font: inherit;
    cursor: pointer;
    touch-action: manipulation;
    transition:
      transform var(--dur-fast) var(--ease),
      box-shadow var(--dur-fast) var(--ease);
  }
  .node:disabled {
    cursor: default;
  }
  .node:not(:disabled):active {
    transform: translateY(4px);
    box-shadow: 0 2px 0 var(--grey-depth);
  }
  .node.done {
    background: var(--theme);
    color: #fff;
    box-shadow: 0 6px 0 var(--depth);
  }
  .node.done:not(:disabled):active {
    box-shadow: 0 2px 0 var(--depth);
  }
  /* Đã học hết nhưng chưa vững: nền nhạt, dấu kiểm màu chủ đạo; đã vững thì nền đặc. */
  .node.done.learned {
    background: color-mix(in srgb, var(--theme) 16%, var(--card));
    color: var(--theme-ink);
    box-shadow: 0 6px 0 color-mix(in srgb, var(--theme) 38%, var(--card));
  }
  .node.done.learned:not(:disabled):active {
    box-shadow: 0 2px 0 color-mix(in srgb, var(--theme) 38%, var(--card));
  }
  .node.current {
    width: 80px;
    height: 80px;
    background: var(--theme);
    color: #fff;
    box-shadow: 0 7px 0 var(--depth);
    --lift: 7px;
  }
  .node.current:not(:disabled):active {
    box-shadow: 0 3px 0 var(--depth);
  }
  /* Vòng quanh nút (vòng sáng, vòng đang chọn) ôm cả mặt nút lẫn phần đế: tâm hạ xuống nửa độ dày đế,
     đường kính cộng thêm độ dày đế; `--gap`: khoảng từ mép khối tới mép ngoài của vòng. */
  .node.current::after,
  .node.sel::before {
    content: '';
    position: absolute;
    top: calc(-1 * var(--gap));
    left: calc(-1 * (var(--lift) / 2 + var(--gap)));
    width: calc(100% + var(--lift) + 2 * var(--gap));
    height: calc(100% + var(--lift) + 2 * var(--gap));
    box-sizing: border-box;
    pointer-events: none;
  }
  /* Vòng sáng lan ra từ nút hiện tại. */
  .node.current::after {
    --gap: 2px;
    border-radius: 50%;
    border: 3px solid var(--accent);
    opacity: 0;
    animation: path-ring 2.4s var(--ease-out) infinite;
    pointer-events: none;
  }
  .node.star {
    border-radius: 22px;
    background: var(--gold-soft);
    color: color-mix(in srgb, var(--gold) 70%, #fff);
    box-shadow: 0 6px 0 #ecdaa0;
  }
  .node.star.done {
    background: var(--gold);
    color: #fff;
    box-shadow: 0 6px 0 var(--gold-deep);
  }
  .node.sel::before {
    --gap: 7px;
    border-radius: 50%;
    border: 3px solid color-mix(in srgb, var(--theme) 38%, transparent);
  }
  /* Nút ngôi sao là ô vuông bo góc: vòng chọn chỉ cao thêm phần đế, không rộng thêm. */
  .node.star.sel::before {
    left: calc(-1 * var(--gap));
    width: calc(100% + 2 * var(--gap));
    border-radius: 29px;
  }
  .node:focus-visible {
    outline: 3px solid var(--theme);
    outline-offset: 4px;
  }
  @media (hover: hover) {
    .node:not(:disabled):hover {
      transform: translateY(-2px);
    }
  }
  .glyph {
    font-size: 1.7rem;
    font-weight: 700;
    line-height: 1;
  }
  .node.current .glyph {
    font-size: 2rem;
  }
  .ico {
    display: grid;
    place-items: center;
  }
  .ico :global(svg) {
    width: 32px;
    height: 32px;
  }
  /* Dấu kiểm bật lên khi nút hiện ra. */
  .slot:global([data-in]) .node.done :global(.check) {
    animation: path-pop var(--dur-slow) var(--ease-spring) calc(var(--d, 0ms) + 220ms) backwards;
  }

  .pill {
    position: absolute;
    left: 50%;
    bottom: calc(100% + 8px);
    transform: translateX(-50%);
    padding: 5px 12px;
    border-radius: 12px;
    background: var(--card);
    border: 2px solid var(--line-strong);
    color: var(--theme);
    font-size: var(--fs-xs);
    font-weight: 800;
    letter-spacing: 0.06em;
    white-space: nowrap;
    box-shadow: 0 3px 0 var(--line-strong);
    pointer-events: none;
  }
  .pill::after {
    content: '';
    position: absolute;
    left: 50%;
    top: 100%;
    width: 10px;
    height: 10px;
    margin-top: -6px;
    background: var(--card);
    border-right: 2px solid var(--line-strong);
    border-bottom: 2px solid var(--line-strong);
    transform: translateX(-50%) rotate(45deg);
  }

  /* Nhãn bên cạnh nút, phía đối diện chiều uốn. */
  .lab {
    position: absolute;
    top: 0;
    transform: translateY(-50%);
    display: grid;
    gap: 1px;
    width: max-content;
    max-width: var(--maxw, 120px);
    white-space: normal;
    line-height: 1.25;
  }
  .lab.right {
    left: 52px;
    text-align: left;
  }
  .lab.left {
    right: 52px;
    text-align: right;
  }
  .slot.current .lab.right {
    left: 58px;
  }
  .slot.current .lab.left {
    right: 58px;
  }
  .lab strong {
    font-size: var(--fs-sm);
    font-weight: 650;
    text-wrap: balance;
  }
  .lab .meta {
    font-size: var(--fs-xs);
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .lab.faint strong {
    color: var(--muted);
  }
  .slot.current .lab strong {
    color: var(--theme-ink);
  }
  .ghost .lab strong {
    color: var(--faint);
    font-weight: 600;
  }

  @keyframes path-float {
    50% {
      transform: translate(-50%, calc(-50% - 4px));
    }
  }
  @keyframes path-ring {
    0% {
      opacity: 0.7;
      transform: scale(1);
    }
    100% {
      opacity: 0;
      transform: scale(1.55);
    }
  }
  @keyframes path-pop {
    0% {
      transform: scale(0);
    }
    60% {
      transform: scale(1.3);
    }
  }

  /* Giảm chuyển động: nút có sẵn, không nhấp nhô, vòng sáng đứng yên mờ. */
  @media (prefers-reduced-motion: reduce) {
    .slot {
      opacity: 1;
      transform: none;
    }
    .slot.current .float {
      animation: none;
    }
    .node.current::after {
      animation: none;
      opacity: 0.5;
    }
    .fill {
      transition: none;
    }
  }
</style>
