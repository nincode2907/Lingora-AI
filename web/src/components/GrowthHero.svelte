<script>
  /**
   * Phần mở đầu của màn Tiến bộ (Lingora Growth). Ba chế độ theo dữ liệu thật:
   *   new    chưa học buổi nào: «Mọi hành trình đều có bước đầu tiên», ba bước, nút «Tiến thêm một bước».
   *   early  đã học nhưng chưa có kiến thức nào ghi nhớ ổn định: số mục đang học và thanh tới mục đầu tiên.
   *   full   số kiến thức ghi nhớ ổn định, +thay đổi theo kỳ (Hôm nay / 7 ngày / 30 ngày), một câu, đường tích luỹ.
   * Chuyển động đều có nghĩa: số đếm lên, đường biểu đồ vẽ ra (lúc vào và mỗi lần đổi kỳ), thanh tiến độ đầy
   * dần, vòng sáng «cột mốc» chỉ khi vừa đạt một cột mốc thật. Nền cực quang chỉ là CSS, rất chậm, tắt khi giảm chuyển động.
   */
  import brand from '../../../assets/brand/brand.json';
  import ScienceIndicator from './ScienceIndicator.svelte';
  import CountUp from './CountUp.svelte';
  import FirstSteps from './FirstSteps.svelte';
  import {
    PERIODS,
    heroPeriod,
    heroSentence,
    seriesPath,
    seriesAxis,
    firstStableRatio,
    daysSince,
  } from '../growth-view.js';
  import { nextSolidStep } from '../dash-view.js';

  let { data, mode, period, onperiod, milestones = [], steps, evidenceReady = false, today = '' } = $props();

  const p = $derived(heroPeriod(data, period));
  const sentence = $derived(heroSentence(p));
  const gained = $derived(p?.stabilised?.total ?? 0);
  const stable = $derived(p?.stable_now ?? data?.progress?.solid_now ?? 0);
  const step = $derived(nextSolidStep(stable));
  const firstDay = $derived(data?.rhythm?.first_day ?? null);
  const tab30 = $derived((data?.progress?.tabs ?? []).find((t) => t.key === '30d'));
  const startedItems = $derived(tab30?.new_items ?? 0);
  const earlyCount = $derived(startedItems > 0 ? startedItems : (tab30?.answers ?? 0));
  const earlyLabel = $derived(startedItems > 0 ? 'Kiến thức sếp đã bắt đầu học' : 'Câu sếp đã trả lời');
  const dayNo = $derived(daysSince(firstDay, today));

  let width = $state(0);
  const H = 150;
  const chart = $derived(width > 40 ? seriesPath(p?.series, { w: width, h: H, pad: 16, minSpan: 4 }) : null);
  const axis = $derived(seriesAxis(p));

  function key(e, i) {
    if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
    e.preventDefault();
    const next = (i + (e.key === 'ArrowRight' ? 1 : -1) + PERIODS.length) % PERIODS.length;
    onperiod(PERIODS[next].value);
    document.getElementById(`gp-${PERIODS[next].value}`)?.focus();
  }
</script>

<section class="hero" aria-labelledby="hero-title">
  <div class="aurora" aria-hidden="true"><i class="a1"></i><i class="a2"></i><i class="a3"></i></div>

  <div class="inner">
    <div class="top">
      <div>
        <p class="eyebrow">{brand.features.growth}</p>
        <h2 id="hero-title" class="title">Hành trình tiến bộ</h2>
        <div class="method"><ScienceIndicator id="progress-tracking" situation="progress" tone="dark" /></div>
      </div>
      {#if mode === 'full'}
        <div class="seg" role="radiogroup" aria-label="Kỳ xem">
          {#each PERIODS as o, i (o.value)}
            <button
              id="gp-{o.value}"
              type="button"
              role="radio"
              aria-checked={o.value === period}
              tabindex={o.value === period ? 0 : -1}
              onclick={() => onperiod(o.value)}
              onkeydown={(e) => key(e, i)}>{o.label}</button>
          {/each}
        </div>
      {/if}
    </div>

    {#if mode === 'new'}
      <div class="new">
        <p class="lead">Mọi hành trình đều có bước đầu tiên.</p>
        <p class="sub">Sếp đã sẵn sàng. Mỗi buổi học sẽ tô thêm một chút ở đây: kiến thức nhớ chắc, ngày đã cố gắng, bằng chứng sếp tự thấy được.</p>
        <FirstSteps {steps} {evidenceReady} dark />
        <a class="btn primary lg go" href="#/quick">Tiến thêm một bước · 5 phút</a>
      </div>
    {:else if mode === 'early'}
      <div class="fig">
        <span class="lbl">{earlyLabel}</span>
        <strong class="big"><CountUp value={earlyCount} /></strong>
      </div>
      <p class="sentence">Mục đầu tiên sẽ ghi nhớ ổn định khi lịch ôn giãn tới 7 ngày. Hôm nay là ngày học thứ {dayNo} của sếp.</p>
      <div class="next">
        <div class="row between"><span>Tới mục ghi nhớ ổn định đầu tiên</span><span class="num">{Math.min(dayNo, 7)}/7 ngày</span></div>
        <div class="progress bar" style="--p: {firstStableRatio(firstDay, today)}"></div>
      </div>
      {#if !(steps?.goal_set && steps?.first_session && (steps?.first_proof || evidenceReady))}
        <FirstSteps {steps} {evidenceReady} dark />
      {/if}
    {:else}
      <div class="fig">
        <span class="lbl">Kiến thức ghi nhớ ổn định</span>
        <div class="figure">
          <strong class="big"><CountUp value={stable} /></strong>
          <span class="delta" class:zero={gained === 0}>
            {#if gained > 0}<CountUp value={gained} prefix="+" /> <span class="in">{p.label === 'Hôm nay' ? 'hôm nay' : `trong ${p.label}`}</span>{:else}<span class="in">chưa có mục mới đạt ổn định trong kỳ này</span>{/if}
          </span>
          {#if milestones.length}<i class="burst" aria-hidden="true"></i>{/if}
        </div>
      </div>
      {#if milestones.length}
        <p class="milestone" role="status">
          <span class="dot" aria-hidden="true"></span>Cột mốc mới: {milestones[0].title}
        </p>
      {/if}
      <p class="sentence">{sentence}</p>

      <div class="chart" bind:clientWidth={width}>
        {#key period}
          {#if chart}
            <svg width={width} height={H} viewBox="0 0 {width} {H}" role="img" aria-label="Số kiến thức ghi nhớ ổn định tích luỹ trong kỳ, từ {p.stable_start} tới {p.stable_now}">
              <defs>
                <linearGradient id="gfill" x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0" stop-color="#1fdf96" stop-opacity="0.42" />
                  <stop offset="1" stop-color="#1fdf96" stop-opacity="0" />
                </linearGradient>
              </defs>
              <path class="area" d={chart.area} fill="url(#gfill)" />
              <path class="line" d={chart.line} pathLength="1" />
              <circle class="end" cx={chart.last.x} cy={chart.last.y} r="5" />
            </svg>
          {/if}
        {/key}
      </div>
      <div class="axis"><span>{axis[0]}</span><span>{axis[1]}</span></div>

      <div class="foot">
        <span class="pill">{p?.minutes ?? 0} phút học</span>
        <span class="pill">{p?.days_studied ?? 0} ngày có học</span>
        {#if step}
          <div class="next">
            <div class="row between"><span>Cột mốc tiếp theo: {step.target} kiến thức ghi nhớ ổn định</span><span class="num">{stable}/{step.target}</span></div>
            <div class="progress bar" style="--p: {step.ratio}"></div>
          </div>
        {/if}
      </div>
    {/if}
  </div>
</section>

<style>
  .hero {
    position: relative;
    overflow: hidden;
    isolation: isolate;
    border-radius: var(--radius-lg);
    color: #fff;
    background: linear-gradient(135deg, #04372b 0%, #05523f 52%, #058261 118%);
    box-shadow: var(--shadow-lg);
    animation: lg-rise var(--dur) var(--ease-out) backwards;
  }
  /* Cực quang: ba vệt sáng mờ trôi rất chậm (CSS thuần, 26–40 giây một vòng). */
  .aurora {
    position: absolute;
    inset: 0;
    z-index: -1;
    overflow: hidden;
    pointer-events: none;
  }
  .aurora i {
    position: absolute;
    border-radius: 50%;
    filter: blur(56px);
    opacity: 0.5;
    will-change: transform;
  }
  .a1 {
    width: 60%;
    aspect-ratio: 1;
    left: -12%;
    top: -38%;
    background: radial-gradient(circle, #1fdf96, transparent 68%);
    animation: drift-a 32s ease-in-out infinite alternate;
  }
  .a2 {
    width: 52%;
    aspect-ratio: 1;
    right: -14%;
    bottom: -46%;
    background: radial-gradient(circle, #3dd6c0, transparent 68%);
    opacity: 0.38;
    animation: drift-b 40s ease-in-out infinite alternate;
  }
  .a3 {
    width: 38%;
    aspect-ratio: 1;
    left: 38%;
    top: 8%;
    background: radial-gradient(circle, #9be7b8, transparent 70%);
    opacity: 0.2;
    animation: drift-c 26s ease-in-out infinite alternate;
  }
  @keyframes drift-a {
    to {
      transform: translate3d(16%, 14%, 0) scale(1.12);
    }
  }
  @keyframes drift-b {
    to {
      transform: translate3d(-18%, -12%, 0) scale(1.08);
    }
  }
  @keyframes drift-c {
    to {
      transform: translate3d(-22%, 20%, 0) scale(1.2);
    }
  }

  .inner {
    padding: 22px 18px 20px;
    display: grid;
    gap: 14px;
  }
  @media (min-width: 768px) {
    .inner {
      padding: 30px 34px 28px;
      gap: 18px;
    }
  }

  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
  }
  .method {
    margin-top: 8px;
  }
  .eyebrow {
    margin: 0;
    font-size: var(--fs-xs);
    font-weight: 750;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: var(--accent);
  }
  .title {
    margin: 2px 0 0;
    font-size: var(--fs-xl);
    font-weight: 700;
    letter-spacing: -0.02em;
    color: rgba(255, 255, 255, 0.92);
  }

  /* Bộ chọn kỳ: viên kính mờ trên nền tối. */
  .seg {
    display: inline-grid;
    grid-auto-flow: column;
    gap: 2px;
    padding: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    border: 1px solid rgba(255, 255, 255, 0.14);
  }
  .seg button {
    min-height: 40px;
    padding: 0 16px;
    border: 0;
    border-radius: 999px;
    background: none;
    color: rgba(255, 255, 255, 0.78);
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 650;
    cursor: pointer;
    touch-action: manipulation;
    transition:
      background var(--dur) var(--ease-out),
      color var(--dur) var(--ease-out);
  }
  .seg button[aria-checked='true'] {
    background: #fff;
    color: #04523f;
  }
  .seg button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }

  .fig {
    display: grid;
    gap: 4px;
  }
  .lbl {
    font-size: var(--fs-sm);
    font-weight: 600;
    color: rgba(255, 255, 255, 0.78);
  }
  .figure {
    position: relative;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px 16px;
  }
  .big {
    font-size: clamp(3.25rem, 14vw, 5rem);
    font-weight: 780;
    line-height: 1;
    letter-spacing: -0.045em;
    font-variant-numeric: tabular-nums;
  }
  .delta {
    font-size: var(--fs-xl);
    font-weight: 750;
    color: var(--accent);
  }
  .delta .in {
    font-size: var(--fs-sm);
    font-weight: 600;
    color: rgba(255, 255, 255, 0.78);
  }
  .delta.zero .in {
    color: rgba(255, 255, 255, 0.66);
  }
  .sentence {
    margin: 0;
    max-width: 58ch;
    font-size: var(--fs-lg);
    line-height: 1.45;
    color: rgba(255, 255, 255, 0.92);
    text-wrap: pretty;
  }

  /* Vòng sáng một lần khi vừa đạt cột mốc thật. */
  .burst {
    position: absolute;
    left: 0.2em;
    top: 50%;
    width: 90px;
    height: 90px;
    margin: -45px 0 0 0;
    border-radius: 50%;
    border: 2px solid var(--accent);
    opacity: 0;
    animation: burst 1.4s var(--ease-out) 0.5s 1;
    pointer-events: none;
  }
  @keyframes burst {
    0% {
      transform: scale(0.4);
      opacity: 0.9;
    }
    100% {
      transform: scale(3.2);
      opacity: 0;
    }
  }
  .milestone {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    width: fit-content;
    margin: 0;
    padding: 6px 14px 6px 10px;
    border-radius: 999px;
    background: rgba(31, 223, 150, 0.16);
    border: 1px solid rgba(31, 223, 150, 0.4);
    font-size: var(--fs-sm);
    font-weight: 650;
  }
  .milestone .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--accent);
  }

  /* Biểu đồ: đường vẽ ra từ trái sang phải, vùng tô hiện dần. */
  .chart {
    width: 100%;
    height: 150px;
  }
  .chart svg {
    display: block;
    overflow: visible;
  }
  .line {
    fill: none;
    stroke: var(--accent);
    stroke-width: 3;
    stroke-linecap: round;
    stroke-linejoin: round;
    stroke-dasharray: 1;
    stroke-dashoffset: 1;
    animation: draw 1.1s var(--ease-out) 0.1s forwards;
  }
  .area {
    animation: lg-fade 0.9s var(--ease) 0.5s backwards;
  }
  .end {
    fill: #fff;
    stroke: var(--accent);
    stroke-width: 3;
    animation: lg-pop 0.4s var(--ease-spring) 1.0s backwards;
  }
  @keyframes draw {
    to {
      stroke-dashoffset: 0;
    }
  }
  .axis {
    display: flex;
    justify-content: space-between;
    margin-top: -6px;
    font-size: var(--fs-xs);
    color: rgba(255, 255, 255, 0.7);
  }

  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .pill {
    padding: 4px 12px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    font-size: var(--fs-sm);
    font-weight: 600;
  }
  .next {
    display: grid;
    gap: 8px;
    flex: 1 1 100%;
    margin-top: 6px;
    font-size: var(--fs-sm);
    color: rgba(255, 255, 255, 0.86);
  }
  .next .num {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .bar {
    background: rgba(255, 255, 255, 0.16);
  }

  /* Người mới. */
  .new {
    display: grid;
    gap: 16px;
    max-width: 560px;
  }
  .lead {
    margin: 0;
    font-size: clamp(1.6rem, 6vw, 2.4rem);
    font-weight: 750;
    line-height: 1.12;
    letter-spacing: -0.03em;
    text-wrap: balance;
  }
  .sub {
    margin: 0;
    color: rgba(255, 255, 255, 0.82);
    line-height: 1.5;
  }
  .go.btn.primary {
    justify-self: start;
    margin-top: 4px;
    background: #fff;
    color: #04523f;
    border-color: transparent;
    box-shadow: 0 6px 18px -6px rgba(0, 0, 0, 0.45);
  }

  @media (prefers-reduced-motion: reduce) {
    .aurora i,
    .burst {
      animation: none;
    }
    .line {
      stroke-dashoffset: 0;
      animation: none;
    }
  }
</style>
