<script>
  /**
   * Ba bước đầu tiên của người mới, tick theo việc đã làm thật (máy chủ báo). Thanh tiến độ đầy theo số bước.
   * `dark`: dùng trên nền xanh đậm của phần mở đầu.
   */
  import { firstStepsList } from '../growth-view.js';

  let { steps, evidenceReady = false, dark = false } = $props();
  const view = $derived(firstStepsList(steps, evidenceReady));
</script>

<div class="fs" class:dark>
  <ol class="steps" aria-label="Ba bước đầu tiên">
    {#each view.list as s (s.key)}
      <li class:done={s.done}>
        <span class="tick" aria-hidden="true">
          {#if s.done}<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"><path d="m5 12.5 4.5 4.5L19 7.5" /></svg>{/if}
        </span>
        <span class="lab">{s.label}<span class="sr"> {s.done ? '(đã xong)' : '(chưa xong)'}</span></span>
      </li>
    {/each}
  </ol>
  <div class="bar progress" style="--p: {view.ratio}" role="img" aria-label="{view.done}/3 bước"></div>
</div>

<style>
  .fs {
    display: grid;
    gap: 14px;
  }
  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 10px;
  }
  li {
    display: flex;
    align-items: center;
    gap: 12px;
    font-weight: 600;
    color: var(--muted);
  }
  li.done {
    color: var(--text);
  }
  .tick {
    flex: none;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    border: 2px dashed var(--line-strong);
    color: #fff;
    transition:
      background var(--dur) var(--ease-out),
      border-color var(--dur) var(--ease-out);
  }
  li.done .tick {
    border: 2px solid var(--theme);
    background: var(--theme);
  }
  .dark li {
    color: rgba(255, 255, 255, 0.72);
  }
  .dark li.done {
    color: #fff;
  }
  .dark .tick {
    border-color: rgba(255, 255, 255, 0.4);
  }
  .dark li.done .tick {
    border-color: var(--accent);
    background: var(--accent);
    color: #04382c;
  }
  .dark .bar {
    background: rgba(255, 255, 255, 0.16);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
