<script>
  import { onMount } from 'svelte';
  import { api } from '../api.js';

  let data = $state(null);
  let error = $state('');

  onMount(async () => {
    try {
      data = await api.coverage();
    } catch (e) {
      error = e.message;
    }
  });

  const pct = (x) => `${Number(x).toLocaleString('vi-VN', { maximumFractionDigits: 1 })}%`;
</script>

<h1>Nguồn dữ liệu</h1>

{#if error}
  <p class="error">{error}</p>
{:else if !data}
  <p class="muted">Đang tải…</p>
{:else}
  <h2>Độ phủ âm Hán Việt (Unihan, trường kVietnamese)</h2>
  <div class="card">
    <table>
      <thead>
        <tr><th>Mẫu số</th><th class="num">Có âm</th><th class="num">Tỉ lệ</th></tr>
      </thead>
      <tbody>
        {#each data.unihan as c (c.scope)}
          <tr>
            <td>{c.label}</td>
            <td class="num">{c.covered}/{c.total}</td>
            <td class="num"><strong>{pct(c.percent)}</strong></td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p class="muted small">
      Chữ không có âm trong Unihan hiện «chưa có dữ liệu» trên màn hình kanji. Nguồn âm Hán Việt bổ sung là câu hỏi
      còn mở, chưa chọn.
    </p>
  </div>

  {#if data.kanjidic2_vietnam_reference?.some((c) => c.covered > 0)}
    <details class="card ref">
      <summary>Số tham khảo: âm «vietnam» ghi trong KANJIDIC2 (chưa dùng để hiển thị)</summary>
      <table>
        <tbody>
          {#each data.kanjidic2_vietnam_reference as c (c.scope)}
            <tr>
              <td>{c.label}</td>
              <td class="num">{c.covered}/{c.total}</td>
              <td class="num">{pct(c.percent)}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    </details>
  {/if}

  <h2>Kho kiến thức</h2>
  <div class="card">
    <table>
      <tbody>
        <tr><td>Từ (mọi cấp JLPT)</td><td class="num">{data.counts.words}</td></tr>
        <tr><td>Từ N5</td><td class="num">{data.counts.words_n5}</td></tr>
        <tr><td>Từ N5 thông dụng (dùng để ôn)</td><td class="num">{data.counts.words_n5_common}</td></tr>
        <tr><td>Kanji</td><td class="num">{data.counts.kanji}</td></tr>
        <tr><td>Thành phần</td><td class="num">{data.counts.components}</td></tr>
      </tbody>
    </table>
  </div>

  {#if data.import}
    <h2>Lần nạp gần nhất</h2>
    <div class="card">
      <p class="small muted">Lúc {new Date(data.import.finished_at).toLocaleString('vi-VN')}</p>
      <table>
        <thead>
          <tr>
            <th>Danh sách JLPT</th><th class="num">Dòng</th><th class="num">Khớp</th>
            <th class="num">Không khớp</th><th class="num">Mơ hồ</th>
          </tr>
        </thead>
        <tbody>
          {#each data.import.jlpt as s (s.level)}
            <tr>
              <td>N{s.level}</td>
              <td class="num">{s.listed}</td>
              <td class="num">{s.matched} ({pct(s.match_percent)})</td>
              <td class="num">{s.unmatched}</td>
              <td class="num">{s.ambiguous}</td>
            </tr>
          {/each}
        </tbody>
      </table>
      <p class="small muted">
        Dòng mơ hồ (khớp nhiều mục JMdict) và dòng không khớp bị bỏ qua, không tự đoán. Trùng cấp dễ hơn:
        {data.import.duplicates}. Chữ viết hoặc cách đọc lệch với JMdict: {data.import.written_mismatch}.
      </p>
      {#each data.import.jlpt as s (s.level)}
        {#if s.unmatched_examples.length || s.ambiguous_examples.length}
          <details>
            <summary class="small">Ví dụ dòng N{s.level} không khớp hoặc mơ hồ</summary>
            <ul class="small ja">
              {#each [...s.unmatched_examples, ...s.ambiguous_examples] as ex, i (i)}
                <li>{ex}</li>
              {/each}
            </ul>
          </details>
        {/if}
      {/each}
      {#if data.import.errors.length}
        <h3>Lỗi khi nạp</h3>
        <ul class="error">
          {#each data.import.errors as e, i (i)}<li>{e}</li>{/each}
        </ul>
      {/if}
      {#if data.import.sources_version}
        <details>
          <summary class="small">Phiên bản dữ liệu gốc</summary>
          <pre class="small">{data.import.sources_version}</pre>
        </details>
      {/if}
    </div>
  {:else}
    <p class="error">Chưa nạp dữ liệu gốc. Xem log của container.</p>
  {/if}

  <h2>Ghi công và giấy phép</h2>
  <div class="card credits small">
    <p>
      <strong>JMdict, KANJIDIC2, KRADFILE</strong>: thuộc Electronic Dictionary Research and Development Group
      (EDRDG), dùng theo giấy phép của EDRDG (Creative Commons Attribution-ShareAlike). Xem
      <a href="https://www.edrdg.org/edrdg/licence.html" target="_blank" rel="noopener">edrdg.org/edrdg/licence.html</a>.
      Bản JSON lấy từ dự án
      <a href="https://github.com/scriptin/jmdict-simplified" target="_blank" rel="noopener">jmdict-simplified</a>.
    </p>
    <p>
      <strong>Danh sách từ JLPT</strong>: danh sách không chính thức của Jonathan Waller (tanos.co.uk), bản có số mục
      JMdict từ dự án
      <a href="https://github.com/stephenmk/yomitan-jlpt-vocab" target="_blank" rel="noopener">yomitan-jlpt-vocab</a>.
      Cấp độ có thể lệch so với đề thi thật.
    </p>
    <p>
      <strong>Unihan</strong> (âm Hán Việt, trường kVietnamese): © Unicode, Inc., dùng theo
      <a href="https://www.unicode.org/license.txt" target="_blank" rel="noopener">giấy phép Unicode</a>.
    </p>
  </div>
{/if}

<style>
  h1 {
    font-size: 1.4rem;
  }
  .ref {
    margin-top: 12px;
  }
  .ref summary {
    cursor: pointer;
    font-size: 0.9rem;
  }
  .credits p {
    margin: 0 0 10px;
  }
  pre {
    white-space: pre-wrap;
    word-break: break-all;
  }
  ul.error {
    padding-left: 28px;
  }
</style>
