<script>
  import { onMount } from 'svelte';
  import brand from '../../assets/brand/brand.json';
  import { parse } from './router.js';
  import Home from './screens/Home.svelte';
  import Review from './screens/Review.svelte';
  import Quick from './screens/Quick.svelte';
  import Lessons from './screens/Lessons.svelte';
  import Lesson from './screens/Lesson.svelte';
  import Kanji from './screens/Kanji.svelte';
  import ComponentMap from './screens/ComponentMap.svelte';
  import Sources from './screens/Sources.svelte';

  let route = $state(parse(location.hash));

  onMount(() => {
    const onHash = () => {
      route = parse(location.hash);
      window.scrollTo(0, 0);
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
    <a href="#/review" class:active={route.name === 'review'}>Ôn tập</a>
    <a href="#/sources" class:active={route.name === 'sources'}>Nguồn</a>
  </nav>
</header>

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
  {:else}
    <Home />
  {/if}
</main>
