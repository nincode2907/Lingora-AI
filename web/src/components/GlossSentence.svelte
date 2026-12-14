<script>
  /**
   * Câu ví dụ có furigana (đoạn ruby) hoặc chữ thường, kèm chú thích ngay trên chữ cho từ hỗ trợ sếp
   * chưa học (rê chuột, nhấn giữ). Props: segs (đoạn của `rubySegments`, hoặc null), text, words.
   */
  import Gloss from './Gloss.svelte';
  import GlossText from './GlossText.svelte';
  import { glossOf } from '../sentence-ruby.js';

  let { segs = null, text = '', words = [] } = $props();
</script>

{#if segs}
  {#each segs as seg, i (i)}
    {@const g = glossOf(seg.text, words)}
    {#if g}
      <Gloss gloss={g}>{#if seg.rt}<ruby>{seg.text}<rt>{seg.rt}</rt></ruby>{:else}{seg.text}{/if}</Gloss>
    {:else if seg.rt}
      <ruby>{seg.text}<rt>{seg.rt}</rt></ruby>
    {:else}
      <GlossText text={seg.text} {words} />
    {/if}
  {/each}
{:else}
  <GlossText {text} {words} />
{/if}
