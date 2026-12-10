<script>
  import { onMount } from 'svelte';
  import brand from '../../assets/brand/brand.json';
  import { api } from './api.js';
  import { parse } from './router.js';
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

  onMount(() => {
    checkFailedJobs();
    const onHash = () => {
      route = parse(location.hash);
      window.scrollTo(0, 0);
      checkFailedJobs();
    };
    window.addEventListener('hashchange', onHash);
    return () => window.removeEventListener('hashchange', onHash);
  });
</script>

<header class="topbar">
  <a class="brand" href="#/">
    <img src="/brand/favicon-32.png" alt="" width="24" height="24" />
    <span>{brand.appName}</span>
  </a>
  <nav>
    <a href="#/lessons" class:active={route.name === 'lessons' || route.name === 'lesson'}>Bài học</a>
    <a href="#/grammar" class:active={route.name === 'grammar' || route.name === 'grammar-item'}>Ngữ pháp</a>
    <a href="#/roadmap" class:active={route.name === 'roadmap' || route.name === 'onboarding'}>Lộ trình</a>
    <a href="#/progress" class:active={route.name === 'progress'}>Tiến bộ</a>
    <a href="#/review" class:active={route.name === 'review'}>Ôn tập</a>
    <a href="#/documents" class:active={route.name === 'documents' || route.name === 'document'}>Tài liệu</a>
    <a href="#/sources" class:active={route.name === 'sources'}>Nguồn</a>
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

<main>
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
    {#key route.status}
      <Coach status={route.status} />
    {/key}
  {:else}
    <Home />
  {/if}
</main>

<style>
  .toast {
    position: fixed;
    left: 12px;
    right: 12px;
    bottom: 12px;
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
  }
</style>
