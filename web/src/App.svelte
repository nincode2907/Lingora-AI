<script>
  import { initBackNav, onRouteChanged } from './back-nav.js';
  import { startAiWatch } from './ai-watch.js';
  import { onMount, flushSync } from 'svelte';
  import brand from '../../assets/brand/brand.json';
  import { api, peek } from './api.js';
  import { parse } from './router.js';
  import { shouldOpenSurvey } from './onboarding.js';
  import { navItems, pick, moreItems, activeKey, moreActive, isWide, isFocus, TOP_KEYS, TAB_KEYS, MORE_ICON } from './nav.js';
  import Home from './screens/Home.svelte';
  import Review from './screens/Review.svelte';
  import Quick from './screens/Quick.svelte';
  import Lessons from './screens/Lessons.svelte';
  import Lesson from './screens/Lesson.svelte';
  import Grammar from './screens/Grammar.svelte';
  import GrammarItem from './screens/GrammarItem.svelte';
  import Kanji from './screens/Kanji.svelte';
  import ComponentMap from './screens/ComponentMap.svelte';
  import Sources from './screens/Sources.svelte';
  import Documents from './screens/Documents.svelte';
  import Document from './screens/Document.svelte';
  import Reading from './screens/Reading.svelte';
  import Profile from './screens/Profile.svelte';
  import Onboarding from './screens/Onboarding.svelte';
  import Roadmap from './screens/Roadmap.svelte';
  import Progress from './screens/Progress.svelte';
  import Coach from './screens/Coach.svelte';
  import AiAdmin from './screens/AiAdmin.svelte';
  import Science from './screens/Science.svelte';
  import CoachChat from './components/CoachChat.svelte';
  import CoachOrb from './components/CoachOrb.svelte';
  import { chatAvailable } from './coach-chat.js';

  let route = $state(parse(location.hash));
  // Mở ở màn chính thì chờ `/goal` rồi mới dựng Home, để khi kho trống không thấy Home nháy lên trước khảo sát.
  let ready = $state(parse(location.hash).name !== 'home');
  const items = navItems(brand);
  const topItems = pick(items, TOP_KEYS);
  const tabItems = pick(items, TAB_KEYS);
  const active = $derived(activeKey(items, route.name));

  // Laptop (≥ 768px) dùng thanh trên đầu, điện thoại dùng thanh tab: «Thêm» chứa các mục khác nhau.
  const wideQuery = typeof matchMedia === 'function' ? matchMedia('(min-width: 768px)') : null;
  let wideNav = $state(wideQuery?.matches ?? false);
  const menuItems = $derived(moreItems(items, wideNav ? TOP_KEYS : TAB_KEYS));
  const inTopMore = $derived(moreActive(items, route.name, TOP_KEYS));
  const inTabMore = $derived(moreActive(items, route.name, TAB_KEYS));

  // Số thẻ đến hạn trên mục «Ôn tập» (lấy từ /summary, cập nhật mỗi lần đổi màn).
  let due = $state(peek('/summary')?.due_now ?? 0);
  async function refreshDue() {
    try {
      // Chỉ thẻ ôn đến hạn (cùng số với «Ôn thẻ đến hạn» ở Hôm nay); thẻ mới nằm ở bài học hôm nay.
      const s = await api.summary();
      due = s?.due_review ?? s?.due_now ?? 0;
    } catch {
      // Không lấy được thì giữ số cũ.
    }
  }

  // Menu «Thêm»: điện thoại là bảng trượt lên trên thanh tab, laptop là menu thả xuống dưới thanh trên đầu.
  // Chỉ có một phần tử id="more-sheet" (phím tắt ôn tập dựa vào id này để nhường phím cho menu).
  let moreOpen = $state(false);
  let sheet = $state(null);
  let opener = null;
  let mainEl = $state(null);
  // Trình duyệt không có View Transitions: màn mới tự mờ dần lên.
  const hasVT = typeof document !== 'undefined' && 'startViewTransition' in document;

  // Tấm Chat với Coach: mở từ nút ở thanh trên đầu, hoặc từ nút “Hỏi Coach” của màn học (StudyHead).
  let chatOpen = $state(false);
  let chatOpener = null;
  function openChat(e) {
    chatOpener = e?.currentTarget ?? document.activeElement;
    moreOpen = false;
    chatOpen = true;
  }
  function closeChat() {
    chatOpen = false;
    chatOpener?.focus?.();
  }

  function toggleMore(e) {
    opener = e.currentTarget;
    moreOpen = !moreOpen;
  }

  // Chế độ tập trung (đang ôn, đang làm Quick): body có class `focus`, điện thoại ẩn thanh tab (app.css).
  $effect(() => {
    document.body.classList.toggle('focus', isFocus(route.name));
  });

  $effect(() => {
    // Mở menu thì đưa focus vào mục đầu, để dùng bàn phím hay trình đọc màn hình đi tiếp được.
    if (moreOpen && sheet) sheet.querySelector('a')?.focus({ preventScroll: true });
  });

  function onKey(e) {
    if (e.key === 'Escape' && moreOpen) {
      moreOpen = false;
      opener?.focus();
    }
  }
  // Việc AI đã thử đủ lần mà vẫn lỗi (máy chủ dừng tự thử): báo một toast, chờ sếp kiểm.
  let failedJobs = $state(0);
  let dismissedAt = $state(0);

  // Theo dõi việc AI ở nền (ai-watch.js): đếm việc lỗi, và khi Coach soạn xong thì các màn tự tải lại
  // kèm một dòng báo ngắn (không báo khi đang ôn, không báo dồn dập).
  let watch = null;
  let aiNote = $state(null);
  let aiNoteTimer = 0;

  function checkFailedJobs() {
    watch?.poke();
  }

  function onJobs(jobs) {
    // Chỉ việc lỗi cần sếp để ý; việc của Coach có lời thay của code thì không báo.
    failedJobs = jobs?.counts?.attention ?? jobs?.counts?.failed ?? 0;
    if (failedJobs < dismissedAt) dismissedAt = failedJobs;
  }

  function onAiToast(note) {
    if (isFocus(route.name)) return;
    aiNote = note;
    clearTimeout(aiNoteTimer);
    aiNoteTimer = setTimeout(() => (aiNote = null), 6000);
  }

  // Lần đầu mở app: chưa có mục tiêu thì vào thẳng khảo sát. Chỉ kiểm một lần khi tải; `/goal` lỗi thì ở lại.
  async function openSurveyOnFirstRun() {
    try {
      const meta = await api.goal();
      // Sếp đã sang màn khác trong lúc chờ thì không kéo về.
      if (shouldOpenSurvey(meta, parse(location.hash).name)) {
        // `replace`: nút Back không quay lại màn chính rồi bị chuyển tiếp lần nữa.
        location.replace('#/onboarding');
        route = parse(location.hash);
      }
    } catch {
      // Máy chủ chưa chạy: vẫn vào màn chính, Home tự báo lỗi.
    } finally {
      ready = true;
    }
  }

  function applyRoute() {
    const prev = route.name;
    route = parse(location.hash);
    moreOpen = false;
    // Back/Forward: về đúng chỗ cũ và nháy nút vừa bấm; màn mới: lên đầu trang.
    onRouteChanged(() => mainEl);
    // Sang màn khác thì đưa focus vào vùng nội dung: nếu để ở liên kết điều hướng vừa bấm thì phím tắt
    // ôn (Space, 1–4) bị bỏ qua. Cùng màn (như đổi bộ lọc ở Coach) thì giữ focus tại chỗ.
    if (route.name !== prev) mainEl?.focus({ preventScroll: true });
  }

  onMount(() => {
    if (!ready) openSurveyOnFirstRun();
    watch = startAiWatch({ fetchJobs: () => api.aiJobs(), onJobs, onToast: onAiToast, coach: brand.features.coach });
    refreshDue();
    const reduce = matchMedia('(prefers-reduced-motion: reduce)');
    const onHash = () => {
      // Màn cũ mờ đi, màn mới nhích lên (app.css, ::view-transition-*); thanh điều hướng đứng yên.
      if (hasVT && !reduce.matches) document.startViewTransition(() => flushSync(applyRoute));
      else applyRoute();
      checkFailedJobs();
      refreshDue();
    };
    const stopBackNav = initBackNav(() => mainEl);
    const onWide = () => (wideNav = wideQuery.matches);
    window.addEventListener('hashchange', onHash);
    window.addEventListener('lingora:coach', openChat);
    wideQuery?.addEventListener('change', onWide);
    return () => {
      window.removeEventListener('hashchange', onHash);
      window.removeEventListener('lingora:coach', openChat);
      wideQuery?.removeEventListener('change', onWide);
      stopBackNav();
      watch?.stop();
      clearTimeout(aiNoteTimer);
    };
  });
</script>

<svelte:window onkeydown={onKey} />

<header class="topbar">
  <a class="brand" href="#/">
    <img src="/brand/favicon-32.png" alt="" width="26" height="26" />
    <span>{brand.appName}</span>
  </a>
  <!-- Laptop: thanh trên đầu 6 mục + «Thêm». Điện thoại: ẩn, dùng thanh tab ở đáy. -->
  <nav class="topnav" aria-label="Điều hướng">
    {#each topItems as it (it.key)}
      <a href={it.href} class:active={active === it.key} aria-current={active === it.key ? 'page' : undefined}>
        <span class="lbl" data-label={it.label}>{it.label}</span>
        {#if it.key === 'review' && due > 0}<span class="count" aria-label="{due} thẻ đến hạn">{due}</span>{/if}
      </a>
    {/each}
    <button
      type="button"
      class="more"
      class:active={inTopMore || (moreOpen && wideNav)}
      aria-expanded={moreOpen && wideNav}
      aria-controls="more-sheet"
      onclick={toggleMore}
    >
      <span class="lbl" data-label="Thêm">Thêm</span>
      <svg viewBox="0 0 24 24" aria-hidden="true" class:open={moreOpen}><path d="m6 9 6 6 6-6" /></svg>
    </button>
  </nav>
  {#if chatAvailable(route.name)}
    <button type="button" class="ask-coach" aria-haspopup="dialog" aria-expanded={chatOpen} onclick={openChat}>
      <CoachOrb state="idle" size={22} decorative />
      <span>Hỏi Coach</span>
    </button>
  {/if}
</header>

{#if failedJobs > dismissedAt}
  <div class="toast" role="alert">
    <span>
      {brand.features.coach}: {failedJobs} việc soạn lỗi sau nhiều lần tự thử lại, đã dừng, chờ sếp kiểm tra.
      <a href="#/ai-admin/failed">Xem hàng đợi</a>
    </span>
    <button type="button" aria-label="Đóng" onclick={() => (dismissedAt = failedJobs)}>×</button>
  </div>
{/if}

{#if aiNote && !(failedJobs > dismissedAt)}
  <div class="toast ok" role="status">
    <span><strong>{aiNote.title}</strong> {aiNote.text}</span>
    <button type="button" aria-label="Đóng" onclick={() => (aiNote = null)}>×</button>
  </div>
{/if}

<main bind:this={mainEl} tabindex="-1" class:wide={isWide(route.name)}>
  <!-- Đổi màn: View Transitions lo hiệu ứng (App.svelte, onHash); không có thì màn mới mờ dần lên. -->
  {#key route.name}
    <div class="screen" class:fallback-anim={!hasVT}>
      {#if route.name === 'review'}
        <Review />
      {:else if route.name === 'quick'}
        <Quick />
      {:else if route.name === 'lessons'}
        <Lessons />
      {:else if route.name === 'lesson'}
        {#key route.id}
          <Lesson id={route.id} />
        {/key}
      {:else if route.name === 'grammar'}
        <Grammar />
      {:else if route.name === 'grammar-item'}
        {#key route.id}
          <GrammarItem id={route.id} />
        {/key}
      {:else if route.name === 'kanji'}
        {#key route.ch}
          <Kanji ch={route.ch} />
        {/key}
      {:else if route.name === 'component'}
        {#key route.ch}
          <ComponentMap ch={route.ch} />
        {/key}
      {:else if route.name === 'sources'}
        <Sources />
      {:else if route.name === 'documents'}
        <Documents />
      {:else if route.name === 'document'}
        {#key route.id}
          <Document id={route.id} />
        {/key}
      {:else if route.name === 'reading'}
        <Reading />
      {:else if route.name === 'profile'}
        <Profile />
      {:else if route.name === 'onboarding'}
        <Onboarding />
      {:else if route.name === 'roadmap'}
        <Roadmap />
      {:else if route.name === 'progress'}
        <Progress />
      {:else if route.name === 'ai'}
        <Coach />
      {:else if route.name === 'ai-admin'}
        <AiAdmin status={route.status} />
      {:else if route.name === 'science'}
        <Science anchor={route.anchor} />
      {:else if ready}
        <Home />
      {:else}
        <!-- Chờ `/goal` lúc mở app: khung chờ giống thẻ «Hôm nay» thay cho chữ «Đang tải…». -->
        <div class="stack" aria-busy="true" aria-label="Đang tải">
          <div class="skeleton sk-title"></div>
          <div class="skeleton sk-block" style="height: 180px"></div>
          <div class="skeleton sk-block" style="height: 80px"></div>
        </div>
      {/if}
    </div>
  {/key}
</main>

{#if moreOpen}
  <button class="backdrop" type="button" tabindex="-1" aria-label="Đóng" onclick={() => (moreOpen = false)}></button>
  <div class="sheet" id="more-sheet" role="dialog" aria-label="Các mục khác" bind:this={sheet}>
    <ul>
      {#each menuItems as it (it.key)}
        <li>
          <a
            href={it.href}
            class:active={active === it.key}
            aria-current={active === it.key ? 'page' : undefined}
            onclick={() => (moreOpen = false)}>{it.label}</a
          >
        </li>
      {/each}
    </ul>
  </div>
{/if}

{#if chatOpen && chatAvailable(route.name)}
  <CoachChat {route} onclose={closeChat} />
{/if}

<nav class="tabbar" aria-label="Điều hướng chính">
  {#each tabItems as it (it.key)}
    <a
      href={it.href}
      class:active={active === it.key && !moreOpen}
      aria-current={active === it.key ? 'page' : undefined}
    >
      <span class="icon">
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d={it.icon} /></svg>
        {#if it.key === 'review' && due > 0}<span class="count" aria-label="{due} thẻ đến hạn">{due > 99 ? '99+' : due}</span>{/if}
      </span>
      <span class="label">{it.label}</span>
    </a>
  {/each}
  <button
    type="button"
    class:active={inTabMore || moreOpen}
    aria-expanded={moreOpen && !wideNav}
    aria-controls="more-sheet"
    onclick={toggleMore}
  >
    <span class="icon"><svg viewBox="0 0 24 24" aria-hidden="true" class="dots"><path d={MORE_ICON} /></svg></span>
    <span class="label">Thêm</span>
  </button>
</nav>

<style>
  /* ---- Thanh trên đầu (laptop) ---- */
  .topnav {
    display: none;
    align-items: center;
    gap: 2px;
    margin-left: auto;
    font-size: 0.95rem;
  }
  .topnav a,
  .topnav .more {
    position: relative;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 38px;
    padding: 0 12px;
    border: 0;
    border-radius: 10px;
    background: none;
    color: var(--muted);
    font: inherit;
    font-weight: 500;
    text-decoration: none;
    white-space: nowrap;
    cursor: pointer;
    transition:
      color var(--dur-fast),
      background-color var(--dur-fast);
  }
  /* Chừa sẵn bề rộng của chữ đậm: mục đang chọn in đậm hơn nhưng không đẩy các mục bên cạnh lệch đi. */
  .topnav .lbl {
    display: inline-flex;
    flex-direction: column;
    align-items: center;
  }
  .topnav .lbl::after {
    content: attr(data-label);
    height: 0;
    overflow: hidden;
    visibility: hidden;
    font-weight: 650;
    user-select: none;
    pointer-events: none;
  }
  .topnav a.active,
  .topnav .more.active {
    color: var(--theme-ink);
    font-weight: 650;
    background: var(--theme-soft);
  }
  .topnav .more svg {
    width: 16px;
    height: 16px;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform var(--dur) var(--ease-out);
  }
  .topnav .more svg.open {
    transform: rotate(180deg);
  }
  .count {
    display: inline-grid;
    place-items: center;
    min-width: 20px;
    height: 20px;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--theme);
    color: #fff;
    font-size: 0.72rem;
    font-weight: 700;
    line-height: 1;
    font-variant-numeric: tabular-nums;
    animation: lg-scale-in var(--dur) var(--ease-spring) backwards;
  }
  @media (hover: hover) {
    .topnav a:not(.active):hover,
    .topnav .more:not(.active):hover {
      color: var(--text);
      background: color-mix(in srgb, var(--theme) 6%, transparent);
    }
  }
  @media (min-width: 768px) {
    .topnav {
      display: flex;
    }
  }
  /* Nút mở Chat với Coach: điện thoại nằm bên phải thanh thương hiệu, laptop nằm sau thanh điều hướng. */
  .ask-coach {
    display: inline-flex;
    align-items: center;
    gap: 7px;
    min-height: 44px;
    margin-left: auto;
    padding: 0 12px 0 8px;
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    background: var(--card);
    color: var(--theme-ink);
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 650;
    white-space: nowrap;
    cursor: pointer;
    touch-action: manipulation;
  }
  .ask-coach:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
  }
  @media (min-width: 768px) {
    .ask-coach {
      min-height: 38px;
      margin-left: 8px;
    }
  }
  /* Máy tính bảng (chạm) dùng thanh trên đầu: ô bấm đủ 44px. */
  @media (pointer: coarse) {
    .topnav a,
    .topnav .more {
      min-height: 44px;
    }
  }

  .toast {
    position: fixed;
    left: 12px;
    right: 12px;
    /* Trên điện thoại nằm trên thanh tab ở đáy. */
    bottom: calc(12px + var(--tabbar-space));
    z-index: 20;
    display: flex;
    align-items: flex-start;
    gap: 8px;
    max-width: 560px;
    margin: 0 auto;
    padding: 12px 14px;
    border: 1px solid color-mix(in srgb, var(--danger) 35%, transparent);
    border-radius: var(--radius);
    background: var(--card);
    color: var(--danger);
    box-shadow: var(--shadow-lg);
    font-size: 0.9rem;
    animation: lg-rise var(--dur) var(--ease-out) backwards;
  }
  .toast span {
    flex: 1;
  }
  /* Báo «Coach vừa soạn xong»: tông chủ đạo, không phải màu lỗi. */
  .toast.ok {
    border-color: color-mix(in srgb, var(--theme) 35%, transparent);
    color: var(--theme-ink);
  }
  .toast button {
    border: 0;
    background: none;
    color: var(--muted);
    font-size: 1.2rem;
    line-height: 1;
    cursor: pointer;
    min-width: 44px;
    min-height: 44px;
    margin: -12px -10px -12px 0;
  }

  /* ---- Thanh tab ở đáy (điện thoại) ---- */
  .tabbar {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 30;
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    height: var(--tabbar-space);
    padding: 0 env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
    background: color-mix(in srgb, var(--card) 97%, transparent);
    backdrop-filter: saturate(1.6) blur(16px);
    -webkit-backdrop-filter: saturate(1.6) blur(16px);
    border-top: 1px solid var(--line);
    view-transition-name: tabbar;
  }
  .tabbar a,
  .tabbar button {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 3px;
    height: var(--tabbar-h);
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--faint);
    font: inherit;
    font-size: 0.72rem;
    font-weight: 500;
    text-decoration: none;
    cursor: pointer;
    touch-action: manipulation;
    transition: color var(--dur-fast);
  }
  .tabbar .icon {
    position: relative;
    display: grid;
    place-items: center;
    width: 52px;
    height: 30px;
    border-radius: 999px;
    transition:
      background-color var(--dur) var(--ease-out),
      transform var(--dur-fast) var(--ease);
  }
  .tabbar .icon .count {
    position: absolute;
    top: -3px;
    left: 30px;
    min-width: 18px;
    height: 18px;
    padding: 0 5px;
    font-size: 0.66rem;
    box-shadow: 0 0 0 2px var(--card);
  }
  .tabbar .label {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tabbar svg {
    width: 22px;
    height: 22px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .tabbar svg.dots {
    stroke-width: 3;
  }
  /* Mục đang chọn: viên thuốc nền nhạt sau icon, chữ đậm màu thương hiệu. */
  .tabbar .active {
    color: var(--theme-ink);
    font-weight: 650;
  }
  .tabbar .active .icon {
    background: var(--theme-soft);
  }
  .tabbar a:active .icon,
  .tabbar button:active .icon {
    transform: scale(0.9);
  }
  .tabbar :focus-visible {
    outline-offset: -4px;
    border-radius: 12px;
  }

  /* ---- Menu «Thêm» ---- */
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 25;
    border: 0;
    padding: 0;
    background: rgba(20, 43, 37, 0.32);
    animation: lg-fade var(--dur) var(--ease) backwards;
  }
  /* Điện thoại: bảng trượt lên ngay trên thanh tab. */
  .sheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: var(--tabbar-space);
    z-index: 26;
    max-height: calc(100dvh - var(--tabbar-space) - 80px);
    overflow-y: auto;
    padding: 14px max(14px, env(safe-area-inset-right)) 14px max(14px, env(safe-area-inset-left));
    background: var(--card);
    border-radius: 22px 22px 0 0;
    box-shadow: var(--shadow-lg);
    animation: lg-sheet-up var(--dur) var(--ease-out) backwards;
  }
  .sheet ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
  .sheet a {
    display: flex;
    align-items: center;
    min-height: 50px;
    padding: 0 16px;
    border-radius: 12px;
    background: var(--surface-2);
    color: var(--text);
    text-decoration: none;
    font-weight: 550;
    transition:
      background-color var(--dur-fast),
      transform var(--dur-fast) var(--ease);
  }
  .sheet a:active {
    transform: scale(0.97);
  }
  .sheet a.active {
    color: var(--theme-ink);
    font-weight: 700;
    background: var(--theme-soft);
  }
  @keyframes lg-sheet-up {
    from {
      transform: translateY(24px);
      opacity: 0;
    }
  }

  :global(body.focus) .tabbar {
    display: none;
  }
  @media (min-width: 768px) {
    .tabbar {
      display: none;
    }
    /* Laptop: menu thả xuống dưới nút «Thêm» (nút cuối của thanh, sát lề phải). */
    .backdrop {
      background: transparent;
      animation: none;
    }
    .sheet {
      top: calc(var(--topbar-h) + env(safe-area-inset-top) + 6px);
      bottom: auto;
      left: auto;
      right: max(16px, env(safe-area-inset-right));
      width: 240px;
      padding: 6px;
      border: 1px solid var(--line);
      border-radius: 14px;
      animation: lg-menu-in var(--dur-fast) var(--ease-out) backwards;
      transform-origin: top right;
    }
    .sheet ul {
      grid-template-columns: 1fr;
      gap: 2px;
    }
    .sheet a {
      min-height: 40px;
      padding: 0 12px;
      border-radius: 9px;
      background: none;
      font-weight: 500;
    }
  }
  @media (min-width: 768px) and (hover: hover) {
    .sheet a:not(.active):hover {
      background: var(--surface-2);
    }
  }
  @keyframes lg-menu-in {
    from {
      opacity: 0;
      transform: translateY(-4px) scale(0.97);
    }
  }
</style>
