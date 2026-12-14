<script>
  /**
   * Tiến bộ kiểu «hành trình» (Lingora Growth): chỗ sếp muốn quay lại sau mỗi buổi học để nhìn lại mình đã đi được bao xa.
   * Hôm nay thúc làm, Lộ trình mời khám phá, Tiến bộ gợi niềm tự hào. Thứ tự từ trên xuống: phần mở đầu (số kiến thức
   * ghi nhớ ổn định, +thay đổi theo kỳ, đường tích luỹ), ba ô Từ vựng / Kanji / Ngữ pháp, nhận định của Lingora Coach,
   * năng lực (radar) và bằng chứng tiến bộ, tổng kết tuần, lịch những ngày đã cố gắng, nhật ký hành trình, số liệu chi tiết (gập).
   * Phần nào hiện lúc nào do `sectionFlags` (growth-view.js) quyết theo dữ liệu thật: người mới không thấy tường số 0.
   * Lệnh Coach chưa có trên máy chủ (404) hoặc lỗi thì thẻ tương ứng ẩn đi. Không điểm, cấp hay xếp hạng.
   */
  import { onMount } from 'svelte';
  import { flashFresh, onAiDone } from '../ai-watch.js';
  import { api, peek } from '../api.js';
  import GrowthHero from '../components/GrowthHero.svelte';
  import CountUp from '../components/CountUp.svelte';
  import CoachInsightCard from '../components/CoachInsightCard.svelte';
  import SkillRadar from '../components/SkillRadar.svelte';
  import ProofCard from '../components/ProofCard.svelte';
  import WeeklyReport from '../components/WeeklyReport.svelte';
  import ActivityHeatmap from '../components/ActivityHeatmap.svelte';
  import ForecastPanel from '../components/ForecastPanel.svelte';
  import ForecastHistory from '../components/ForecastHistory.svelte';
  import { orbState } from '../coach-state.js';
  import { signed, shortDay } from '../dash-view.js';
  import { heroPeriod, sectionFlags, stageOf, coachMode, newMilestones, firstStepsList } from '../growth-view.js';
  import { LEVEL_LABELS } from '../calendar.js';

  // Có số cũ trong bộ nhớ thì hiện ngay, không phát lại hiệu ứng vào màn.
  const cached = peek('/progress');
  const rv = cached ? '' : 'reveal';
  const SEEN_KEY = 'lingora.growth.milestones';

  let data = $state(cached ?? null);
  let evidence = $state(peek('/progress/evidence') ?? null);
  let coach = $state({ insights: null, brief: null, weekly: null, ok: false });
  let period = $state('7d');
  let milestones = $state([]);
  let error = $state('');

  function loadCoach() {
    return Promise.allSettled([api.coachInsights(3), api.coachBrief(), api.coachWeekly()]).then(([i, b, w]) => {
      coach = {
        insights: i.status === 'fulfilled' ? i.value : null,
        brief: b.status === 'fulfilled' ? b.value : null,
        weekly: w.status === 'fulfilled' ? w.value : null,
        ok: [i, b, w].some((r) => r.status === 'fulfilled'),
      };
    });
  }

  // Coach soạn xong ở nền (nhận định, tổng kết tuần, bằng chứng): tải lại, phần đổi nháy nhẹ.
  onMount(() =>
    onAiDone(async () => {
      const before = JSON.stringify([coach.insights, coach.weekly]);
      await loadCoach();
      try {
        evidence = await api.evidence();
      } catch {
        // Không bắt buộc.
      }
      if (JSON.stringify([coach.insights, coach.weekly]) !== before) flashFresh();
    }),
  );

  onMount(async () => {
    const coachLoad = loadCoach();
    try {
      data = await api.progress();
      announce();
    } catch (e) {
      error = e.message;
    }
    try {
      evidence = await api.evidence();
    } catch {
      // Bằng chứng hằng tuần không bắt buộc cho màn hình này.
    }
    await coachLoad;
  });

  /** Cột mốc thật vừa đạt hôm nay mà màn này chưa từng báo: hiện một lần, nhớ ở máy. */
  function announce() {
    try {
      const seen = JSON.parse(localStorage.getItem(SEEN_KEY) ?? '[]');
      const fresh = newMilestones(data.achievements, seen, today);
      milestones = fresh;
      localStorage.setItem(SEEN_KEY, JSON.stringify([...new Set([...seen, ...data.achievements.map((a) => a.code)])]));
    } catch {
      milestones = [];
    }
  }

  const today = $derived(data?.rhythm?.heatmap?.at(-1)?.day ?? '');
  const stage = $derived(stageOf(data));
  const flags = $derived(data ? sectionFlags(data, { coachOk: coach.ok, weekly: coach.weekly, evidence }) : {});
  const hero = $derived(heroPeriod(data, period));
  const mode = $derived(stage === 'new' ? 'new' : flags.chart ? 'full' : 'early');
  const steps = $derived(data?.first_steps ?? null);
  const evidenceReady = $derived(evidence?.status === 'ready');
  const orb = $derived(orbState(coach.brief, null, coach.insights, null));
  const cmode = $derived(coachMode(coach.insights, coach.brief));
  const tabs = $derived(data?.progress.tabs ?? []);
  const dailyMinutes = $derived(data ? data.rhythm.calendar.filter((d) => d.minutes > 0).slice(-14).reverse() : []);
  const maxMinutes = $derived(Math.max(1, ...dailyMinutes.map((d) => d.minutes)));
  const periodName = $derived(hero?.label === 'Hôm nay' ? 'hôm nay' : hero ? hero.label : '');
  const isToday = $derived(hero?.label === 'Hôm nay');

  const TILES = [
    { key: 'words', label: 'Từ vựng' },
    { key: 'kanji', label: 'Kanji' },
    { key: 'grammar', label: 'Ngữ pháp' },
  ];

  function diff(a, b) {
    if (b === null || b === undefined) return '';
    const d = a - b;
    return d === 0 ? 'bằng tuần trước' : d > 0 ? `+${d} phút so với tuần trước` : `${d} phút so với tuần trước`;
  }
</script>

{#if error}<p class="error">{error}</p>{/if}

{#if !data && !error}
  <!-- Khung chờ đúng hình nội dung: phần mở đầu, ba ô, hai cột. -->
  <div class="stack-lg" aria-busy="true" aria-label="Đang tải">
    <div class="skeleton sk-block" style="height: 340px; border-radius: var(--radius-lg)"></div>
    <div class="tiles3">
      <div class="skeleton sk-block" style="height: 96px"></div>
      <div class="skeleton sk-block" style="height: 96px"></div>
      <div class="skeleton sk-block" style="height: 96px"></div>
    </div>
    <div class="skeleton sk-block" style="height: 220px"></div>
  </div>
{:else if data}
  <header class="page-head">
    <h1>Tiến bộ</h1>
  </header>

  <div class="stack-lg">
    <GrowthHero {data} {mode} {period} onperiod={(v) => (period = v)} {milestones} {steps} {evidenceReady} {today} />

    {#if flags.tiles}
      {#if isToday}
        <!-- Tổng kết ngày (nhanxet 14/12/2026, mục 6): thành quả học hôm nay là trọng tâm; mục mới chưa thể
             ổn định ngay nên số «ổn định» chỉ là dòng phụ. Màn dài hạn (tuần, tháng) vẫn lấy ổn định làm chính. -->
        <section class="today-sum" aria-labelledby="today-sum-h">
          <h2 id="today-sum-h" class="small muted">Thành quả học tập hôm nay</h2>
          <ul class="tiles3" aria-label="Kiến thức mới đã tiếp cận hôm nay">
            {#each TILES as t, i (t.key)}
              <li class="tile {rv}" style="--i: {i}">
                <span class="t-l">{t.label}</span>
                <strong class="t-n"><CountUp value={hero?.started?.[t.key] ?? 0} prefix="+" /></strong>
                <span class="t-s">đã tiếp cận</span>
                {#if (hero?.stabilised?.[t.key] ?? 0) > 0}<span class="t-new">+{hero.stabilised[t.key]} ổn định</span>{/if}
              </li>
            {/each}
          </ul>
          {#if (hero?.started?.total ?? 0) > 0}
            <p class="small building">
              <strong>Đang xây dựng trí nhớ dài hạn.</strong> {hero.started.total} kiến thức mới cần được luyện và kiểm chứng ở những buổi tiếp theo.
            </p>
          {/if}
          {#if hero?.started_kanji?.length}
            <div class="kanji-today" aria-label="Kanji hôm nay">
              <span class="small muted">Kanji hôm nay</span>
              <ul>
                {#each hero.started_kanji as k (k)}<li class="ja">{k}</li>{/each}
              </ul>
            </div>
          {/if}
        </section>
      {:else}
        <!-- Ba ô: kiến thức mới ghi nhớ ổn định theo loại, trong kỳ đang chọn. -->
        <ul class="tiles3" aria-label="Kiến thức mới ghi nhớ ổn định, {periodName}">
          {#each TILES as t, i (t.key)}
            <li class="tile {rv}" style="--i: {i}">
              <span class="t-l">{t.label}</span>
              <strong class="t-n"><CountUp value={hero?.stabilised?.[t.key] ?? 0} prefix="+" /></strong>
              <span class="t-s">ổn định trong {periodName}</span>
              <!-- Mục mới học chưa thể ổn định ngay: hiện riêng để «+0» không bị hiểu là chưa học gì. -->
              {#if (hero?.started?.[t.key] ?? 0) > 0}<span class="t-new">{hero.started[t.key]} mới học, chờ ôn</span>{/if}
            </li>
          {/each}
        </ul>
      {/if}
    {/if}

    {#if cmode}
      <div class="fresh-wrap" data-ai-fresh><CoachInsightCard mode={cmode} insights={coach.insights} brief={coach.brief} {orb} /></div>
    {/if}

    {#if flags.radar || flags.proof}
      <div class="split">
        {#if flags.radar}<SkillRadar skills={data.skills} />{/if}
        {#if flags.proof}<ProofCard proof={data.proof} {evidence} />{/if}
      </div>
    {/if}

    <!-- Bốn chỉ số độ phủ, ghi nhớ, vận dụng, sẵn sàng thi: chuyển từ Lộ trình sang đây (nhanxet Phần 3). -->
    <ForecastPanel parts={['metrics']} />
    <ForecastHistory />

    {#if flags.weekly}
      <WeeklyReport weekly={coach.weekly} />
    {/if}

    {#if flags.heatmap}
      <ActivityHeatmap rhythm={data.rhythm} {today} />
    {/if}

    {#if flags.journal}
      <section class="card {rv}" style="--i: 2">
        <div class="row between head-row">
          <h2>Nhật ký hành trình</h2>
          <a class="small link-a" href="#/roadmap">Xem lộ trình</a>
        </div>
        <ol class="tl">
          {#each data.journey as j (j.at + j.title)}
            <li>
              <span class="muted small">{j.at.slice(0, 10).split('-').reverse().join('/')}</span>
              <strong>{j.title}</strong>
              <span class="muted small">{j.detail}</span>
            </li>
          {/each}
        </ol>
      </section>
    {/if}

    {#if flags.details}
      <!-- Số liệu chi tiết: gập lại, dành cho lúc muốn xem kỹ. Có cả số thô của tuần so với tuần trước. -->
      <details class="card more {rv}" style="--i: 3">
        <summary>
          <span>
            <strong>Số liệu chi tiết</strong>
            <span class="muted small">Theo kỳ, tuần so với tuần trước, thời gian học</span>
          </span>
          <svg class="chev" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
        </summary>
        <div class="more-grid">
          <section>
            <h3>Theo kỳ</h3>
            <div class="table-wrap">
              <table>
                <thead>
                  <tr><th>Kỳ</th><th class="num">Phút</th><th class="num">Ngày học</th><th class="num">Mục mới</th><th class="num">Được củng cố</th></tr>
                </thead>
                <tbody>
                  {#each tabs as t (t.key)}
                    <tr>
                      <td>{t.label}</td>
                      <td class="num">{t.minutes}</td>
                      <td class="num">{t.days_studied}</td>
                      <td class="num">{t.new_items}</td>
                      <td class="num">{signed(t.solid_gained)}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>

            <h3 class="gap-top">Tuần so với tuần trước</h3>
            {#if data.progress.weeks.length >= 2}
              <div class="table-wrap">
                <table>
                  <thead>
                    <tr><th>Tuần từ</th><th class="num">Phút</th><th class="num">Ngày</th><th class="num">Mới</th><th class="num">Củng cố</th></tr>
                  </thead>
                  <tbody>
                    {#each data.progress.weeks as w (w.from)}
                      <tr>
                        <td>{shortDay(w.from)}</td>
                        <td class="num">{w.minutes}</td>
                        <td class="num">{w.days_studied}</td>
                        <td class="num">{w.new_items}</td>
                        <td class="num">{w.solid_gained}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
              {#if diff(data.progress.weeks[0].minutes, data.progress.weeks[1].minutes)}
                <p class="vs-week"><span class="badge ok">{diff(data.progress.weeks[0].minutes, data.progress.weeks[1].minutes)}</span></p>
              {/if}
            {:else}
              <p class="muted small">Số so sánh hiện từ tuần thứ hai.</p>
            {/if}
            <p class="muted small vs-week">{data.progress.vs_yesterday.text}</p>
          </section>

          <section>
            <div class="row between sub-head">
              <h3>Thời gian học</h3>
              <span class="muted small">{data.progress.sessions} buổi hoàn thành{data.progress.sessions_started > data.progress.sessions ? ` · ${data.progress.sessions_started} buổi đã mở` : ''}</span>
            </div>
            <p class="total"><span class="num-xl">{data.progress.total_minutes}</span> <span class="muted">phút tích luỹ</span></p>
            {#if dailyMinutes.length}
              <ul class="mins">
                {#each dailyMinutes as d (d.day)}
                  <li>
                    <span class="d">{shortDay(d.day)}</span>
                    <span class="progress" style="--p: {d.minutes / maxMinutes}"></span>
                    <span class="m">{d.minutes}′</span>
                    <span class="badge lvl">{['Chưa học', 'Học nhẹ', 'Học vừa', 'Học nhiều'][d.activity] ?? ''}</span>
                  </li>
                {/each}
              </ul>
            {:else}
              <p class="muted small">Chưa có ngày nào ghi thời gian.</p>
            {/if}
            <details class="how">
              <summary>Cách tính chuỗi và độ đều đặn</summary>
              <p class="muted small">{data.rhythm.rule}</p>
            </details>
          </section>
        </div>
      </details>
    {/if}
  </div>
{/if}

<style>
  .fresh-wrap {
    border-radius: var(--radius);
  }
  /* Ô lưới không co hẹp hơn nội dung (bảng rộng): bảng tự cuộn ngang trong .table-wrap. */
  .stack-lg > :global(*),
  .stack > :global(*) {
    min-width: 0;
  }
  .page-head {
    margin-bottom: 14px;
  }
  .head-row {
    margin-bottom: 12px;
  }
  .head-row h2 {
    margin: 0;
  }

  /* ---- Ba ô theo loại ---- */
  .tiles3 {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }
  .tile {
    display: grid;
    align-content: start;
    gap: 2px;
    padding: 14px 14px 12px;
    border-radius: var(--radius);
    background: var(--card);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-sm);
  }
  .t-l {
    font-size: var(--fs-sm);
    font-weight: 650;
    color: var(--muted);
  }
  .t-n {
    font-size: clamp(1.75rem, 7vw, 2.5rem);
    line-height: 1.05;
    letter-spacing: -0.03em;
    color: var(--theme);
    font-variant-numeric: tabular-nums;
  }
  .t-s {
    font-size: var(--fs-xs);
    color: var(--faint);
    line-height: 1.3;
  }
  .today-sum {
    display: grid;
    gap: 10px;
  }
  .today-sum h2 {
    margin: 0;
    font-weight: 650;
  }
  .building {
    margin: 0;
  }
  .kanji-today {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .kanji-today ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .kanji-today li {
    min-width: 40px;
    padding: 4px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    text-align: center;
    font-size: 1.25rem;
  }
  .t-new {
    margin-top: 4px;
    font-size: var(--fs-xs);
    font-weight: 600;
    color: var(--muted);
    line-height: 1.3;
  }
  @media (min-width: 768px) {
    .tiles3 {
      gap: 16px;
    }
    .tile {
      padding: 18px 22px 16px;
    }
  }

  /* ---- Nhật ký: trục dọc, mỗi mốc một chấm ---- */
  .link-a {
    font-weight: 600;
    text-decoration: none;
  }
  .tl {
    list-style: none;
    margin: 0;
    padding: 0 0 0 26px;
    display: grid;
    gap: 16px;
    position: relative;
  }
  .tl::before {
    content: '';
    position: absolute;
    left: 5px;
    top: 8px;
    bottom: 8px;
    width: 2px;
    border-radius: 2px;
    background: var(--line);
  }
  .tl li {
    position: relative;
    display: grid;
    gap: 1px;
  }
  .tl li::before {
    content: '';
    position: absolute;
    left: -26px;
    top: 5px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--card);
    border: 3px solid var(--theme);
  }

  /* ---- Số liệu chi tiết (gập) ---- */
  .more {
    padding: 0;
    background: var(--surface-2);
    box-shadow: none;
  }
  .more > summary {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 60px;
    padding: 12px 18px;
    cursor: pointer;
    list-style: none;
  }
  .more > summary::-webkit-details-marker {
    display: none;
  }
  .more > summary > span:first-child {
    flex: 1;
    display: grid;
    gap: 1px;
    min-width: 0;
  }
  .chev {
    flex: none;
    color: var(--muted);
    transition: transform var(--dur) var(--ease);
  }
  .more[open] > summary .chev {
    transform: rotate(180deg);
  }
  .more-grid {
    display: grid;
    gap: 24px;
    padding: 18px;
    border-top: 1px solid var(--line);
  }
  @media (min-width: 768px) {
    .more > summary {
      padding: 14px 22px;
    }
    .more-grid {
      padding: 20px 22px 24px;
    }
  }
  @media (min-width: 1024px) {
    .more-grid {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      gap: 36px;
      align-items: start;
    }
  }
  .more h3 {
    margin: 0 0 10px;
    font-size: var(--fs-md);
  }
  .sub-head {
    margin-bottom: 10px;
  }
  .sub-head h3 {
    margin: 0;
  }
  .more h3.gap-top {
    margin-top: 22px;
  }
  .vs-week {
    margin: 10px 0 0;
  }
  .total {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin-bottom: 12px;
  }
  .mins {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .mins li {
    display: grid;
    grid-template-columns: 44px 1fr 42px auto;
    align-items: center;
    gap: 10px;
    font-size: var(--fs-sm);
  }
  .mins .d {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .mins .m {
    text-align: right;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .mins .lvl {
    min-width: 84px;
    justify-content: center;
  }
</style>
