<script>
  /**
   * Thẻ tổng kết cuối lượt (Quick, Ôn tập). Một lần khi hiện ra (dưới 1 giây): dấu kiểm được vẽ,
   * một vòng mờ lan nhẹ ra, các số đếm lên đến giá trị thật. Không pháo giấy, không điểm thưởng.
   *
   * Props:
   *  - title: tiêu đề; sub: một dòng ấm áp dưới tiêu đề (tuỳ chọn);
   *  - stats: [{ value, label, unit?, plus? }] số liệu thật; số nguyên thì đếm lên, chữ thì hiện nguyên;
   *  - week: có hiện khối «Tiến bộ nhỏ, tích lũy lớn» (dải 7 ngày của tuần này lấy từ /progress) hay
   *    không (mặc định có; chỉ hiện khi tuần này có ít nhất một ngày học);
   *  - note: dòng nhỏ ngay dưới các hành động (tuỳ chọn);
   *  - children: phần thân thêm (ví dụ so với hôm qua); actions: các hành động tiếp theo.
   */
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { weekBar } from '../home-finish.js';

  let { title, sub = '', stats = [], week = true, note = '', children, actions } = $props();

  let bar = $state(null);

  onMount(async () => {
    if (!week) return;
    try {
      const b = weekBar((await api.progress()).rhythm?.calendar);
      if (b && b.studied > 0) bar = b;
    } catch {
      // Khối này chỉ thêm ngữ cảnh; không có thì thôi.
    }
  });

  const counts = (v) => typeof v === 'number' && Number.isInteger(v) && v >= 0;
</script>

<section class="card raised done">
  <div class="check" aria-hidden="true">
    <i class="ring"></i>
    <span class="disc">
      <svg viewBox="0 0 48 48" width="44" height="44">
        <path d="M13 25.5l8 8 15-17" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round" stroke-linejoin="round" pathLength="1" />
      </svg>
    </span>
  </div>
  <div class="head reveal" style="--i: 1">
    <h1>{title}</h1>
    {#if sub}<p class="sub">{sub}</p>{/if}
  </div>

  <div class="body reveal" style="--i: 2">
    {#if stats.length}
      <div class="figures" style="--cols: {stats.length}">
        {#each stats as s (s.label)}
          <div class="fig">
            <strong>{#if s.plus}+{/if}{#if counts(s.value)}<span class="sr-only">{s.value}</span><span class="count" aria-hidden="true" style="--to: {s.value}"></span>{:else}{s.value}{/if}{#if s.unit}<small>{s.unit}</small>{/if}</strong>
            <span>{s.label}</span>
          </div>
        {/each}
      </div>
    {/if}
    {@render children?.()}
  </div>

  {#if bar}
    <div class="week reveal" style="--i: 3" data-testid="week-context">
      <p class="week-title">Tiến bộ nhỏ, tích lũy lớn</p>
      <p class="muted small">Sếp đã học {bar.studied} ngày trong tuần này.</p>
      <div class="segs" role="img" aria-label="Tuần này đã học {bar.studied} trên 7 ngày">
        {#each bar.segments as s, i (i)}
          <i class="seg" class:on={s.on} class:today={s.today} style="--k: {i}"></i>
        {/each}
      </div>
    </div>
  {/if}

  <div class="actions-col reveal" style="--i: 4">
    {@render actions?.()}
    {#if note}<p class="note">{note}</p>{/if}
  </div>
</section>

<style>
  /* Số đếm lên bằng CSS: --n là số nguyên được hoạt hoạ, counter() in ra. Trình duyệt chưa hỗ trợ
     @property thì số hiện thẳng giá trị cuối; máy bật «giảm chuyển động» cũng vậy (app.css). */
  @property --n {
    syntax: '<integer>';
    initial-value: 0;
    inherits: false;
  }

  .done {
    display: grid;
    justify-items: center;
    gap: 16px;
    padding: 32px 20px 24px;
    text-align: center;
    background: linear-gradient(180deg, var(--theme-soft), var(--card) 200px);
  }
  @media (min-width: 768px) {
    .done {
      max-width: 560px;
      margin: 0 auto;
      padding: 44px 40px 32px;
    }
  }

  /* Dấu kiểm trong vòng đồng tâm mờ. */
  .check {
    position: relative;
    display: grid;
    place-items: center;
    width: 112px;
    height: 112px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--theme) 7%, #fff);
    animation: lg-scale-in 360ms var(--ease-spring) backwards;
  }
  .check::before {
    content: '';
    position: absolute;
    inset: 11px;
    border-radius: 50%;
    border: 1.5px solid color-mix(in srgb, var(--theme) 22%, #fff);
  }
  .disc {
    display: grid;
    place-items: center;
    width: 72px;
    height: 72px;
    border-radius: 50%;
    background: color-mix(in srgb, var(--theme) 16%, #fff);
    color: var(--theme);
  }
  /* Vòng mờ lan ra rồi tan, một lần. */
  .ring {
    position: absolute;
    inset: 0;
    border-radius: 50%;
    border: 2px solid var(--theme);
    animation: ring 650ms var(--ease-out) 150ms both;
    pointer-events: none;
  }
  @keyframes ring {
    from {
      opacity: 0.4;
      transform: scale(0.9);
    }
    to {
      opacity: 0;
      transform: scale(1.6);
    }
  }
  .check path {
    stroke-dasharray: 1;
    animation: draw 420ms var(--ease-out) 220ms backwards;
  }
  @keyframes draw {
    from {
      stroke-dashoffset: 1;
    }
  }

  .head {
    display: grid;
    gap: 6px;
  }
  h1 {
    margin: 0;
    font-size: var(--fs-2xl);
    letter-spacing: -0.02em;
    color: var(--theme-ink);
    text-wrap: balance;
  }
  .sub {
    margin: 0;
    color: var(--muted);
  }

  .body {
    display: grid;
    gap: 12px;
    width: 100%;
    justify-items: center;
  }
  .body :global(p) {
    margin: 0;
  }

  /* Các số lớn, không khung, đúng như tờ giấy chứ không phải bảng điều khiển. */
  .figures {
    display: grid;
    grid-template-columns: repeat(var(--cols, 3), minmax(0, 1fr));
    gap: 8px;
    width: 100%;
    padding: 8px 0 16px;
    border-bottom: 1px solid var(--line);
  }
  .fig {
    display: grid;
    gap: 2px;
  }
  .fig strong {
    font-size: var(--fs-2xl);
    font-weight: 750;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
    color: var(--theme-ink);
  }
  .fig strong small {
    margin-left: 4px;
    font-size: var(--fs-md);
    font-weight: 650;
  }
  .fig > span {
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .count {
    --n: var(--to);
    counter-reset: v var(--n);
    animation: count 600ms var(--ease-out) 150ms backwards;
  }
  .count::after {
    content: counter(v);
  }
  @keyframes count {
    from {
      --n: 0;
    }
  }

  /* Dải 7 ngày của tuần: ngày đã học tô xanh, ngày chưa tới để trống. */
  .week {
    display: grid;
    gap: 4px;
    width: 100%;
    padding: 14px 16px 16px;
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--theme) 7%, #fff);
    text-align: left;
  }
  .week p {
    margin: 0;
  }
  .week-title {
    font-weight: 700;
  }
  .segs {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 6px;
    margin-top: 8px;
  }
  .seg {
    position: relative;
    height: 8px;
    border-radius: 999px;
    background: color-mix(in srgb, var(--theme) 14%, #fff);
    overflow: hidden;
  }
  .seg.on::after {
    content: '';
    position: absolute;
    inset: 0;
    border-radius: inherit;
    background: var(--theme);
    transform-origin: left center;
    animation: seg-fill 300ms var(--ease-out) calc(200ms + var(--k) * 50ms) backwards;
  }
  @keyframes seg-fill {
    from {
      transform: scaleX(0);
    }
  }

  .actions-col {
    display: grid;
    gap: 8px;
    width: 100%;
    max-width: 420px;
    margin-top: 4px;
  }
  .note {
    margin: 6px 0 0;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
