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

{#snippet ruby(seg)}
  {#each seg.parts ?? [seg] as p, j (j)}{#if p.rt}<ruby>{p.text}<rt>{p.rt}</rt></ruby>{:else}{p.text}{/if}{/each}
{/snippet}

{#if segs}
  {#each segs as seg, i (i)}
    {@const g = glossOf(seg.text, words)}
    {#if g}
      <Gloss gloss={g}>{@render ruby(seg)}</Gloss>
    {:else if seg.rt || seg.parts}
      {@render ruby(seg)}
    {:else}
      <GlossText text={seg.text} {words} />
    {/if}
  {/each}
{:else}
  <GlossText {text} {words} />
{/if}
