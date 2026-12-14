<script>
  // Chữ có chú thích cho các từ hỗ trợ sếp chưa học (thay cho khối «Từ hỗ trợ chưa học» dưới câu).
  import Gloss from './Gloss.svelte';
  import { glossSegments } from '../sentence-ruby.js';
  import { plainQuotes } from '../text-decode.js';

  let { text = '', words = [] } = $props();
  const segs = $derived(glossSegments(plainQuotes(text), words));
</script>

{#each segs as s, i (i)}{#if s.gloss}<Gloss gloss={s.gloss}>{s.text}</Gloss>{:else}{s.text}{/if}{/each}
