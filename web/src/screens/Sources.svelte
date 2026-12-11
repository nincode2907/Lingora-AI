<script>
  /**
   * Nguồn dữ liệu: số lượng trong kho, độ phủ âm Hán Việt (Unihan), lần nạp danh sách JLPT gần nhất
   * (thành công hoặc thất bại) và ghi công, giấy phép của các nguồn.
   */
  import { onMount } from 'svelte';
  import { api, peek } from '../api.js';
  import brand from '../../../assets/brand/brand.json';
  import { ratio } from '../dash-view.js';

  // Có số cũ trong bộ nhớ thì hiện ngay, không phát lại hiệu ứng vào màn.
  const cached = peek('/stats/coverage');
  const rv = cached ? '' : 'reveal';

  let data = $state(cached ?? null);
  let error = $state('');

  onMount(async () => {
    try {
      data = await api.coverage();
    } catch (e) {
      error = e.message;
    }
  });

  const pct = (x) => `${Number(x).toLocaleString('vi-VN', { maximumFractionDigits: 1 })}%`;
  const fmt = (n) => (n ?? 0).toLocaleString('vi-VN');
  // Chất lượng khớp nói bằng lời: từ phần trăm phủ.
  const verdict = (percent) =>
    percent >= 95
      ? { cls: 'ok', text: 'Gần như đủ' }
      : percent >= 50
        ? { cls: 'warn', text: 'Phủ một phần' }
        : { cls: 'bad', text: 'Còn thiếu nhiều' };
  const jlptListed = $derived((data?.import?.jlpt ?? []).reduce((a, s) => a + s.listed, 0));
  const jlptMatched = $derived((data?.import?.jlpt ?? []).reduce((a, s) => a + s.matched, 0));
  const jlptPct = $derived(jlptListed ? (jlptMatched / jlptListed) * 100 : 0);
  const uniJoyo = $derived(data?.unihan?.find((c) => c.scope === 'joyo'));
  const uniAll = $derived(data?.unihan?.find((c) => c.scope === 'all'));
  const when = (ts) => new Date(ts).toLocaleString('vi-VN', { dateStyle: 'medium', timeStyle: 'short' });
</script>

<header class="page-head">
  <div>
    <h1>Nguồn dữ liệu</h1>
    <p>Kho từ, kanji và ngữ pháp trong Lingora đến từ các nguồn mở dưới đây. Trang này nói mỗi nguồn cho gì và khớp tốt đến đâu.</p>
  </div>
</header>

{#if error}
  <p class="error">{error}</p>
{:else if !data}
  <div class="stack-lg" aria-busy="true" aria-label="Đang tải">
    <div class="grid-auto">
      {#each [0, 1, 2] as n (n)}<div class="skeleton sk-block" style="height: 170px"></div>{/each}
    </div>
  </div>
{:else}
  <div class="stack-lg">
    <!-- Mỗi nguồn một thẻ: cho gì, số thật, và chất lượng khớp bằng lời. -->
    <section class="grid-auto src-grid {rv}" aria-label="Các nguồn dữ liệu">
      <article class="card src">
        <div class="src-head"><h2>JMdict</h2><span class="badge ok">Nền của kho từ</span></div>
        <p class="what">Từ điển Nhật – Anh mở: cho nghĩa tiếng Anh và cách đọc của từng từ.</p>
        <p class="num-line"><strong>{fmt(data.counts.words)}</strong> từ trong kho · {fmt(data.import?.dict_forms)} dạng chữ viết và cách đọc</p>
        <p class="note">Nghĩa tiếng Việt không có sẵn ở đây: do {brand.features.coach} soạn và luôn có nhãn “AI”.</p>
      </article>

      <article class="card src">
        <div class="src-head">
          <h2>Danh sách JLPT</h2>
          {#if data.import}<span class="badge {verdict(jlptPct).cls}">{verdict(jlptPct).text}</span>{/if}
        </div>
        <p class="what">Quyết định từ nào thuộc N5 đến N1 (danh sách không chính thức của Jonathan Waller).</p>
        {#if data.import}
          <p class="num-line">
            <strong>{fmt(jlptMatched)}</strong>/{fmt(jlptListed)} dòng khớp được với JMdict ({pct(jlptPct)})
          </p>
          <div class="progress" style="--p: {ratio(jlptPct)}"></div>
          <p class="note">Dòng không khớp chắc chắn thì bị bỏ, không tự đoán. Cấp độ có thể lệch so với đề thi thật.</p>
        {/if}
      </article>

      <article class="card src">
        <div class="src-head"><h2>KANJIDIC2</h2><span class="badge ok">Nền của kanji</span></div>
        <p class="what">Thông tin từng chữ kanji: âm On, âm Kun, số nét, lớp học, nghĩa tiếng Anh.</p>
        <p class="num-line"><strong>{fmt(data.counts.kanji)}</strong> kanji{#if data.import?.kanji_joyo}, trong đó {fmt(data.import.kanji_joyo)} chữ jōyō (thông dụng){/if}</p>
      </article>

      <article class="card src">
        <div class="src-head">
          <h2>KRADFILE</h2>
          {#if data.import}
            <span class="badge {data.import.kradfile_unknown_kanji ? 'warn' : 'ok'}">{data.import.kradfile_unknown_kanji ? 'Còn chữ chưa rõ' : 'Đủ cho mọi chữ'}</span>
          {/if}
        </div>
        <p class="what">Cho biết mỗi chữ kanji ghép từ những thành phần nào: nền của “Nhìn chữ, hiểu cấu tạo”.</p>
        <p class="num-line">
          <strong>{fmt(data.counts.components)}</strong> thành phần
          {#if data.import?.component_links}· {fmt(data.import.component_links)} liên kết chữ – thành phần{/if}
        </p>
        <p class="note">Đây là cách phân tách để học, không phải giải thích nguồn gốc lịch sử của chữ.</p>
      </article>

      <article class="card src">
        <div class="src-head">
          <h2>Unihan</h2>
          {#if uniJoyo}<span class="badge {verdict(uniJoyo.percent).cls}">{verdict(uniJoyo.percent).text}</span>{/if}
        </div>
        <p class="what">Cho âm Hán Việt (trường kVietnamese) của kanji.</p>
        {#if uniJoyo && uniAll}
          <p class="num-line">
            <strong>{pct(uniJoyo.percent)}</strong> kanji jōyō có âm ({fmt(uniJoyo.covered)}/{fmt(uniJoyo.total)}); toàn kho {pct(uniAll.percent)}
          </p>
          <div class="progress" style="--p: {ratio(uniJoyo.percent)}"></div>
        {/if}
        <p class="note">Chữ chưa có âm hiện “chưa có dữ liệu” ở trang kanji; sếp hoặc Lingora Coach điền thêm được (có nhãn nguồn).</p>
      </article>

      <article class="card src">
        <div class="src-head"><h2>OpenJLPT</h2><span class="badge ok">Nền của ngữ pháp</span></div>
        <p class="what">Danh sách mẫu ngữ pháp theo cấp, nghĩa tiếng Anh, cách ghép và câu ví dụ gốc.</p>
        {#if data.import?.grammar}
          <p class="num-line">
            <strong>{fmt(data.import.grammar.imported)}</strong> mẫu: {#each [5, 4, 3, 2, 1] as lv, i (lv)}{i ? ' · ' : ''}N{lv} {data.import.grammar.by_level?.[lv] ?? 0}{/each}
          </p>
        {/if}
        <p class="note">Phần giải thích tiếng Việt do {brand.features.coach} soạn dựa trên dữ liệu này.</p>
      </article>
    </section>

    {#if data.import_failure}
      <section class="card fail {rv}" style="--i: 2">
        <div class="row between head-row">
          <h2>Lần nạp thất bại gần nhất</h2>
          <span class="badge bad">{when(data.import_failure.finished_at)}</span>
        </div>
        <p class="small muted">
          Lần nạp này đã bị huỷ toàn bộ, kho giữ nguyên bản hợp lệ trước đó; khởi động lại container để thử nạp lại.
        </p>
        <ul class="error errs">
          {#each data.import_failure.errors as e, i (i)}<li>{e}</li>{/each}
        </ul>
      </section>
    {/if}
    {#if !data.import}
      <p class="error">Chưa nạp được dữ liệu gốc. Xem log của container.</p>
    {/if}

    <!-- Chi tiết kỹ thuật: thu gọn mặc định. -->
    <details class="tech card {rv}" style="--i: 2">
      <summary>
        <span>Chi tiết kỹ thuật</span>
        <span class="muted small">số lượng, độ phủ, bảng đối chiếu từng cấp, phiên bản dữ liệu</span>
      </summary>
      <div class="tech-body">
        <div class="stats five">
          <div class="stat"><strong>{data.counts.words}</strong><span>từ (mọi cấp JLPT)</span></div>
          <div class="stat"><strong>{data.counts.words_n5}</strong><span>từ N5</span></div>
          <div class="stat"><strong>{data.counts.words_n5_common}</strong><span>từ N5 thông dụng (dùng để ôn)</span></div>
          <div class="stat"><strong>{data.counts.kanji}</strong><span>kanji</span></div>
          <div class="stat"><strong>{data.counts.components}</strong><span>thành phần</span></div>
        </div>

        <div class="tech-cols">
          <section>
            <h3>Độ phủ âm Hán Việt (Unihan)</h3>
            <p class="muted small">Tỉ lệ kanji đã có âm Hán Việt trong dữ liệu gốc.</p>
            <ul class="cov">
              {#each data.unihan as c (c.scope)}
                <li>
                  <div class="row between">
                    <span>{c.label}</span>
                    <span class="small"><strong>{pct(c.percent)}</strong> <span class="muted">· {c.covered}/{c.total}</span></span>
                  </div>
                  <div class="progress" style="--p: {ratio(c.percent)}"></div>
                </li>
              {/each}
            </ul>
            <details class="how">
              <summary>Chữ không có âm thì sao</summary>
              <p class="muted small">
                Chữ không có âm trong Unihan hiện “chưa có dữ liệu” trên màn hình kanji. Nguồn âm Hán Việt bổ sung là câu
                hỏi còn mở, chưa chọn.
              </p>
            </details>
            {#if data.kanjidic2_vietnam_reference?.some((c) => c.covered > 0)}
              <details class="how">
                <summary>Số tham khảo: âm “vietnam” trong KANJIDIC2</summary>
                <p class="muted small">Chưa dùng để hiển thị.</p>
                <div class="table-wrap">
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
                </div>
              </details>
            {/if}
          </section>

          {#if data.import}
            <section>
              <div class="row between head-row">
                <h3>Lần nạp thành công gần nhất</h3>
                <span class="badge ok">{when(data.import.finished_at)}</span>
              </div>
              <div class="table-wrap">
                <table>
                  <thead>
                    <tr>
                      <th>Danh sách JLPT</th><th class="num">Dòng</th><th>Khớp</th>
                      <th class="num">Không khớp</th><th class="num">Mơ hồ</th><th class="num">Lệch cặp</th>
                    </tr>
                  </thead>
                  <tbody>
                    {#each data.import.jlpt as s (s.level)}
                      <tr>
                        <td><strong>N{s.level}</strong></td>
                        <td class="num">{s.listed}</td>
                        <td class="match">
                          <span class="small">{s.matched} <span class="muted">({pct(s.match_percent)})</span></span>
                          <span class="progress thin" style="--p: {ratio(s.match_percent)}"></span>
                        </td>
                        <td class="num">{s.unmatched}</td>
                        <td class="num">{s.ambiguous}</td>
                        <td class="num">{s.mismatched}</td>
                      </tr>
                    {/each}
                  </tbody>
                </table>
              </div>
              <details class="how">
                <summary>Cách đối chiếu</summary>
                <p class="small muted">
                  “Khớp” là dòng có đúng cặp chữ viết – cách đọc trong mục JMdict. Dòng mơ hồ (khớp nhiều mục), dòng
                  lệch cặp (có số mục JMdict nhưng mục đó không có cặp chữ–âm của dòng) và dòng không khớp đều bị bỏ
                  qua, không tự đoán. Trùng cấp dễ hơn: {data.import.duplicates}.
                  {#if data.import.words_retired}
                    Lần nạp này gỡ {data.import.words_retired} từ không còn trong danh sách đã đối chiếu (thường do
                    bản nạp cũ nạp sai): các từ này không còn vào phần ôn, thẻ và lịch sử ôn vẫn được giữ.
                  {/if}
                </p>
              </details>
              {#each data.import.jlpt as s (s.level)}
                {#if s.unmatched_examples.length || s.ambiguous_examples.length || s.mismatched_examples?.length}
                  <details class="how">
                    <summary>Ví dụ dòng N{s.level} không khớp, mơ hồ hoặc lệch cặp</summary>
                    <ul class="small ja">
                      {#each [...s.unmatched_examples, ...s.ambiguous_examples, ...(s.mismatched_examples ?? [])] as ex, i (i)}
                        <li>{ex}</li>
                      {/each}
                    </ul>
                  </details>
                {/if}
              {/each}
              {#if data.import.errors.length}
                <h3>Lỗi khi nạp</h3>
                <ul class="error errs">
                  {#each data.import.errors as e, i (i)}<li>{e}</li>{/each}
                </ul>
              {/if}
              {#if data.import.sources_version}
                <details class="how">
                  <summary>Phiên bản dữ liệu gốc</summary>
                  <pre class="small">{data.import.sources_version}</pre>
                </details>
              {/if}
            </section>
          {/if}
        </div>
      </div>
    </details>

    <section class="card credits small {rv}" style="--i: 3">
      <h2>Ghi công và giấy phép</h2>
      <div class="credits-cols">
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
          <strong>Mẫu ngữ pháp</strong> (danh sách theo cấp, nghĩa tiếng Anh, cách ghép, ghi chú và câu ví dụ gốc): từ
          <a href="https://github.com/evanclan/OpenJLPT" target="_blank" rel="noopener">OpenJLPT</a>
          của evanclan, giấy phép
          <a href="https://creativecommons.org/licenses/by-sa/4.0/" target="_blank" rel="noopener">CC BY-SA 4.0</a>. Lingora
          gộp năm tệp theo cấp thành một danh sách và đổi tên cột <code>meaning</code> thành <code>meaning_en</code>; phần
          tiếng Việt do {brand.features.coach} soạn dựa trên dữ liệu đó.
        </p>
        <p>
          <strong>Unihan</strong> (âm Hán Việt, trường kVietnamese): © Unicode, Inc., dùng theo
          <a href="https://www.unicode.org/license.txt" target="_blank" rel="noopener">giấy phép Unicode</a>.
        </p>
      </div>
    </section>
  </div>
{/if}

<style>
  /* Ô lưới không co hẹp hơn nội dung (bảng rộng): bảng tự cuộn ngang trong .table-wrap. */
  .stack-lg > :global(*),
  .stack > :global(*) {
    min-width: 0;
  }

  .stats.five {
    grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
  }
  .stats.five .stat strong {
    font-size: var(--fs-2xl);
  }
  @media (max-width: 559px) {
    .stats.five {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
    .stats.five .stat:last-child {
      grid-column: 1 / -1;
    }
  }
  .stats.five .stat span {
    line-height: 1.3;
  }
  .head-row {
    margin-bottom: 8px;
  }
  .head-row h2 {
    margin: 0;
  }
  .cov {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 14px;
  }
  .cov li {
    display: grid;
    gap: 6px;
  }
  .how {
    margin-top: 14px;
  }
  .how summary {
    cursor: pointer;
    min-height: 32px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .how + .how {
    margin-top: 2px;
  }
  .how p {
    margin: 6px 0 0;
  }
  .how ul {
    margin: 6px 0 0;
    padding-left: 20px;
  }
  .match {
    min-width: 120px;
  }
  .match .progress {
    display: block;
    height: 5px;
    margin-top: 4px;
  }
  .errs {
    margin: 10px 0 0;
    padding-left: 28px;
  }
  .fail {
    border-color: color-mix(in srgb, var(--danger) 30%, var(--line));
  }
  .src-grid {
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr));
    align-items: stretch;
  }
  .src {
    display: grid;
    align-content: start;
    gap: 8px;
  }
  .src-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 10px;
  }
  .src-head h2 {
    margin: 0;
    font-size: var(--fs-lg);
  }
  .src p {
    margin: 0;
  }
  .src .what {
    color: var(--text);
  }
  .src .num-line {
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .src .num-line strong {
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
  .src .note {
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .tech {
    padding: 0;
  }
  .tech > summary {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 12px;
    min-height: 56px;
    padding: 16px 20px;
    font-weight: 700;
    cursor: pointer;
  }
  .tech > summary .small {
    font-weight: 400;
  }
  .tech-body {
    display: grid;
    gap: 22px;
    padding: 18px 20px 22px;
    border-top: 1px solid var(--line);
  }
  .tech-cols {
    display: grid;
    gap: 28px;
  }
  @media (min-width: 1024px) {
    .tech-cols {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1.5fr);
      gap: 36px;
      align-items: start;
    }
  }
  .tech h3 {
    margin: 0 0 4px;
    font-size: var(--fs-md);
  }
  .credits-cols {
    display: grid;
    gap: 0 28px;
  }
  @media (min-width: 1024px) {
    .credits-cols {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .credits h2 {
    margin: 0 0 12px;
  }
  .credits p {
    margin: 0 0 12px;
    color: var(--muted);
  }
  .credits strong {
    color: var(--text);
  }
  pre {
    white-space: pre-wrap;
    word-break: break-all;
  }
</style>
