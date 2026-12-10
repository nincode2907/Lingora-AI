<script>
  import { onMount } from 'svelte';
  import brand from '../../assets/brand/brand.json';
  import { api } from './api.js';
  import { parse } from './router.js';
  import { shouldOpenSurvey } from './onboarding.js';
  import { navItems, pick, moreItems, activeKey, moreActive, isWide, TOP_KEYS, TAB_KEYS, MORE_ICON } from './nav.js';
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

  let route = $state(parse(location.hash));
  // Mở ở màn chính thì chờ `/goal` rồi mới dựng Home, để khi kho trống không thấy Home nháy lên trước khảo sát.
  let ready = $state(route.name !== 'home');
  const items = navItems(brand);
  const topItems = pick(items, TOP_KEYS);
  const tabItems = pick(items, TAB_KEYS);
  const extraItems = moreItems(items);
  const active = $derived(activeKey(items, route.name));
  const inMore = $derived(moreActive(items, route.name));
  // Bảng «Thêm» của thanh tab ở đáy (chỉ điện thoại).
  let moreOpen = $state(false);
  let sheet = $state(null);
  let moreBtn = $state(null);
  let mainEl = $state(null);

  function toggleMore() {
    moreOpen = !moreOpen;
  }

  $effect(() => {
    // Mở bảng thì đưa focus vào mục đầu, để dùng bàn phím hay trình đọc màn hình đi tiếp được.
    if (moreOpen && sheet) sheet.querySelector('a')?.focus({ preventScroll: true });
  });

  function onKey(e) {
    if (e.key === 'Escape' && moreOpen) {
      moreOpen = false;
      moreBtn?.focus();
    }
  }
  // Việc AI đã thử đủ lần mà vẫn lỗi (máy chủ dừng tự thử): báo một toast, chờ sếp kiểm.
  let failedJobs = $state(0);
  let dismissedAt = $state(0);

  async function checkFailedJobs() {
    try {
      const jobs = await api.aiJobs();
      failedJobs = jobs?.counts?.failed ?? 0;
      if (failedJobs < dismissedAt) dismissedAt = failedJobs;
    } catch {
      // Không lấy được trạng thái thì thôi, không chặn việc học.
    }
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

  onMount(() => {
    if (!ready) openSurveyOnFirstRun();
    checkFailedJobs();
    const onHash = () => {
      route = parse(location.hash);
      moreOpen = false;
      window.scrollTo(0, 0);
      // Đưa focus vào vùng nội dung: nếu để ở liên kết điều hướng vừa bấm thì phím tắt ôn (Space, 1–4) bị bỏ qua.
      mainEl?.focus({ preventScroll: true });
      checkFailedJobs();
    };
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  });
</script>

<svelte:window onkeydown={onKey} />

<header class="topbar">
  <a class="brand" href="#/">
    <img src="/brand/favicon-32.png" alt="" width="24" height="24" />
    <span>{brand.appName}</span>
  </a>
  <!-- Laptop: thanh trên đầu đủ mục. Điện thoại: ẩn, dùng thanh tab ở đáy. -->
  <nav aria-label="Điều hướng">
    {#each topItems as it (it.key)}
      <a href={it.href} class:active={active === it.key} aria-current={active === it.key ? 'page' : undefined}>
        {it.label}
      </a>
    {/each}
  </nav>
</header>

{#if failedJobs > dismissedAt}
  <div class="toast" role="alert">
    <span>
      {brand.features.coach}: {failedJobs} việc soạn lỗi sau nhiều lần tự thử lại, đã dừng chờ sếp kiểm.
      <a href="#/ai/failed">Xem hàng đợi</a>
    </span>
    <button type="button" aria-label="Đóng" onclick={() => (dismissedAt = failedJobs)}>×</button>
  </div>
{/if}

<main bind:this={mainEl} tabindex="-1" class:wide={isWide(route.name)}>
  <!-- Đổi màn thì màn mới mờ dần lên; chỉ có hiệu ứng khi hiện, không chồng hai màn. -->
  {#key route.name}
    <div class="screen">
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
        <Coach status={route.status} />
      {:else if ready}
        <Home />
      {:else}
        <p class="muted">Đang tải…</p>
      {/if}
    </div>
  {/key}
</main>

{#if moreOpen}
  <button class="backdrop" type="button" tabindex="-1" aria-label="Đóng" onclick={() => (moreOpen = false)}></button>
  <div class="sheet" id="more-sheet" role="dialog" aria-label="Các mục khác" bind:this={sheet}>
    <ul>
      {#each extraItems as it (it.key)}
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

<nav class="tabbar" aria-label="Điều hướng chính">
  {#each tabItems as it (it.key)}
    <a
      href={it.href}
      class:active={active === it.key && !moreOpen}
      aria-current={active === it.key ? 'page' : undefined}
    >
      <svg viewBox="0 0 24 24" aria-hidden="true"><path d={it.icon} /></svg>
      <span>{it.label}</span>
    </a>
  {/each}
  <button
    type="button"
    class:active={inMore || moreOpen}
    aria-expanded={moreOpen}
    aria-controls="more-sheet"
    bind:this={moreBtn}
    onclick={toggleMore}
  >
    <svg viewBox="0 0 24 24" aria-hidden="true" class="dots"><path d={MORE_ICON} /></svg>
    <span>Thêm</span>
  </button>
</nav>

<style>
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
    padding: 10px 12px;
    border: 1px solid var(--danger);
    border-radius: var(--radius);
    background: var(--card);
    color: var(--danger);
    box-shadow: 0 4px 16px rgba(0, 0, 0, 0.12);
    font-size: 0.9rem;
    animation: lg-rise var(--dur) var(--ease) backwards;
  }
  .toast span {
    flex: 1;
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
    background: var(--card);
    border-top: 1px solid var(--line);
  }
  .tabbar a,
  .tabbar button {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
    height: var(--tabbar-h);
    min-width: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: 0.72rem;
    text-decoration: none;
    cursor: pointer;
    touch-action: manipulation;
    transition: color var(--dur-fast);
  }
  .tabbar span {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tabbar svg {
    width: 24px;
    height: 24px;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.8;
    stroke-linecap: round;
    stroke-linejoin: round;
    transition: transform var(--dur-fast) var(--ease);
  }
  .tabbar svg.dots {
    stroke-width: 3;
  }
  .tabbar .active {
    color: var(--theme);
    font-weight: 600;
  }
  .tabbar a:active svg,
  .tabbar button:active svg {
    transform: scale(0.9);
  }
  .tabbar :focus-visible {
    outline-offset: -4px;
    border-radius: 10px;
  }

  /* Bảng «Thêm»: trượt lên ngay trên thanh tab. */
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 25;
    border: 0;
    padding: 0;
    background: rgba(23, 48, 42, 0.28);
    animation: lg-fade var(--dur) var(--ease) backwards;
  }
  .sheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: var(--tabbar-space);
    z-index: 26;
    max-height: calc(100dvh - var(--tabbar-space) - 80px);
    overflow-y: auto;
    padding: 8px max(12px, env(safe-area-inset-right)) 8px max(12px, env(safe-area-inset-left));
    background: var(--card);
    border-radius: 16px 16px 0 0;
    box-shadow: 0 -6px 24px rgba(0, 0, 0, 0.12);
    animation: lg-rise var(--dur) var(--ease) backwards;
  }
  .sheet ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 4px;
  }
  .sheet a {
    display: flex;
    align-items: center;
    min-height: 48px;
    padding: 0 14px;
    border-radius: 10px;
    color: var(--text);
    text-decoration: none;
    font-weight: 500;
    transition: background-color var(--dur-fast);
  }
  .sheet a:active {
    background: var(--bg);
  }
  .sheet a.active {
    color: var(--theme);
    font-weight: 700;
    background: var(--bg);
  }

  @media (min-width: 768px) {
    .tabbar,
    .backdrop,
    .sheet {
      display: none;
    }
  }
</style>
